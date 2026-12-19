"""Bounded glTF 2.0 reader, binary packer, accessor decoder and scene walker."""

from __future__ import annotations

import base64
import binascii
from collections import defaultdict
import math
import re
import struct
from urllib.parse import unquote

from .common import JSON_MAX, FILE_MAX, decode, encode, integer, read, relative, require, vector
from .geometry import IDENTITY, add, matrix, mul, product, bounds, transform, transpose, zup

COMPONENTS = {5120: "b", 5121: "B", 5122: "h", 5123: "H", 5125: "I", 5126: "f"}
WIDTHS = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT2": 4, "MAT3": 9, "MAT4": 16}
MAX_ROWS = 3_000_000
MAX_VALUES = 12_000_000
MAX_TRIANGLES = 1_000_000
MAX_PARTS = 32768
MAX_PIXELS = 64 * 1024 * 1024


def at(items, i, label):
    require(
        isinstance(items, list) and type(i) is int and 0 <= i < len(items),
        f"invalid {label} reference {i!r}",
    )
    return items[i]


def pad(data, byte=b"\0"):
    return bytes(data) + byte * (-len(data) % 4)


def glb(doc, binary):
    header = encode(doc)
    require(len(header) <= JSON_MAX, "glTF JSON exceeds 16 MiB")
    header, data = pad(header, b" "), pad(binary)
    size = 28 + len(header) + len(data)
    require(size <= FILE_MAX, "self-contained GLB exceeds 128 MiB")
    return (
        struct.pack("<4sIII4s", b"glTF", 2, size, len(header), b"JSON")
        + header
        + struct.pack("<I4s", len(data), b"BIN\0")
        + data
    )


def chunks(raw):
    require(len(raw) >= 20, "truncated GLB")
    magic, version, size, length, kind = struct.unpack_from("<4sIII4s", raw)
    require(
        (magic, version, size, kind) == (b"glTF", 2, len(raw), b"JSON")
        and length % 4 == 0
        and 20 + length <= size,
        "invalid GLB header or JSON chunk",
    )
    end = 20 + length
    doc = decode(raw[20:end])
    if end == size:
        return doc, None
    require(end + 8 <= size, "truncated GLB BIN chunk")
    n, kind = struct.unpack_from("<I4s", raw, end)
    require(
        kind == b"BIN\0" and n % 4 == 0 and end + 8 + n == size,
        "invalid GLB BIN chunk or unsupported trailing chunk",
    )
    return doc, raw[end + 8 :]


def uri_path(uri):
    require(
        isinstance(uri, str) and len(uri) <= 2048 and not re.search(r"[?#]|%(?![0-9A-Fa-f]{2})", uri),
        "expected a local, relative glTF URI",
    )
    return unquote(uri, errors="strict")


def image_type(data):
    if data.startswith(b"\x89PNG\r\n\x1a\n"):
        require(len(data) >= 33 and data[12:16] == b"IHDR", "truncated PNG")
        width, height = struct.unpack_from(">II", data, 16)
        require(
            0 < width <= 8192 and 0 < height <= 8192 and width * height <= 16_777_216,
            "image dimensions exceed limit",
        )
        return "image/png"
    if data.startswith(b"\xff\xd8\xff"):
        return "image/jpeg"
    raise ValueError("expected PNG or JPEG image")


def load_image(data):
    try:
        from PIL import Image
        from io import BytesIO
    except ImportError:
        raise ValueError("image conversion requires Pillow, see docs/interchange.md") from None
    image = Image.open(BytesIO(data), formats=["PNG", "JPEG"])
    w, h = image.size
    require(
        max(w, h) <= 8192 and w * h <= 16_777_216 and not getattr(image, "is_animated", False),
        "expected still image up to 16 megapixels",
    )
    image.load()
    return image


def pack_resources(doc, bin_chunk, base):
    """Embed only local data, resolving sibling resources once. No URI is fetched."""
    resources = {}
    binary = bytearray()
    offsets = []
    budgets = [0]
    require(
        len(doc.get("buffers", [])) <= 1024 and len(doc.get("images", [])) <= 2048, "too many resources"
    )

    def resource(uri):
        require(isinstance(uri, str), "expected string URI")
        if uri.startswith("data:"):
            head, sep, data = uri.partition(",")
            require(
                sep
                and head
                in (
                    "data:application/octet-stream;base64",
                    "data:image/png;base64",
                    "data:image/jpeg;base64",
                    "data:application/gltf-buffer;base64",
                ),
                "unsupported data URI",
            )
            try:
                return base64.b64decode(data, validate=True)
            except binascii.Error as exc:
                raise ValueError("invalid base64 data") from exc
        if uri not in resources:
            path = relative(base, uri_path(uri))
            data = read(path, FILE_MAX - budgets[0])
            budgets[0] += len(data)
            resources[uri] = data
        return resources[uri]

    for i, item in enumerate(doc.get("buffers", [])):
        n = integer(item["byteLength"], 1)
        if "uri" in item:
            data = resource(item["uri"])
            require(len(data) == n, f"buffer {i} byteLength mismatch")
        else:
            require(
                i == 0 and bin_chunk is not None and n <= len(bin_chunk) <= n + 3,
                "missing or invalid GLB buffer",
            )
            data = bin_chunk[:n]
        offsets.append(len(binary))
        require(len(binary) + n <= FILE_MAX, "combined buffers exceed 128 MiB")
        binary.extend(pad(data))
    for view in doc.get("bufferViews", []):
        require(
            "EXT_meshopt_compression" not in view.get("extensions", {}), "decode meshopt before import"
        )
        i = view["buffer"]
        data = at(doc.get("buffers"), i, "buffer")
        start, n = integer(view.get("byteOffset", 0)), integer(view["byteLength"], 1)
        require(start + n <= data["byteLength"], "bufferView exceeds declared buffer")
        view.update(buffer=0, byteOffset=start + offsets[i])
    for item in doc.get("images", []):
        if "uri" in item:
            require("bufferView" not in item, "image has both URI and bufferView")
            data = resource(item.pop("uri"))
            require(len(binary) + len(data) <= FILE_MAX, "embedded images exceed 128 MiB")
            mime = image_type(data)
            require(item.get("mimeType", mime) == mime, "image MIME type disagrees with data")
            views = doc.setdefault("bufferViews", [])
            item.update(bufferView=len(views), mimeType=mime)
            views.append({"buffer": 0, "byteOffset": len(binary), "byteLength": len(data)})
            binary.extend(pad(data))
    require(binary, "no glTF geometry buffer")
    primary = doc["buffers"][0].copy() if len(doc["buffers"]) == 1 else {}
    primary.pop("uri", None)
    doc["buffers"] = [{**primary, "byteLength": len(binary)}]
    return bytes(binary), resources


class Model:
    def __init__(self, doc, binary, *, resources=None, original=None, source="glb", notices=None):
        require(doc["asset"]["version"] == "2.0", "expected glTF 2.0")
        self.doc, self.binary = doc, binary
        self.resources, self.original = resources or {}, original
        self.source, self.notices = source, notices or []
        self.cache = {}
        self._values = 0
        self._geometry = {}
        self.parts = []
        self.parent = {}
        self.world = {}
        self.verbatim = False
        self.instances = {}
        self._skin_matrices = {}
        self.snapshot_doc = doc
        self.expand_instances()
        self._walk()

    def expand_instances(self):
        """Evaluate EXT_mesh_gpu_instancing as ordinary linked child transforms.

        The source document is retained separately for the untouched snapshot.
        The same walk then handles hierarchy, reflections and expanded budgets.
        """
        ext = "EXT_mesh_gpu_instancing"
        original = self.doc["nodes"]
        require(isinstance(original, list) and len(original) <= MAX_PARTS, "too many glTF nodes")
        for node in original:
            require(
                isinstance(node.get("name", ""), str) and len(node.get("name", "")) <= 1024,
                "invalid or excessive glTF node name",
            )
        if not any(ext in n.get("extensions", {}) for n in original):
            return
        nodes = list(original)
        self.doc = {**self.doc, "nodes": nodes}
        for label in ("extensionsUsed", "extensionsRequired"):
            if label in self.doc:
                kept = [code for code in self.doc[label] if code != ext]
                if kept:
                    self.doc[label] = kept
                else:
                    del self.doc[label]
        kinds = {"TRANSLATION": "VEC3", "ROTATION": "VEC4", "SCALE": "VEC3"}
        for idx, node in enumerate(original):
            if ext not in node.get("extensions", {}):
                continue
            require(
                "mesh" in node and "skin" not in node, "GPU instancing requires an unskinned mesh node"
            )
            attrs = node["extensions"][ext]["attributes"]
            require(1 <= len(attrs) <= 32, "invalid instance attribute count")
            rows = {key: self.rows(acc, kinds.get(key)) for key, acc in attrs.items()}
            counts = {len(values) for values in rows.values()}
            require(len(counts) == 1, "mismatched instance attribute lengths")
            count = counts.pop()
            require(len(nodes) + count <= MAX_PARTS, "expanded instance node budget exceeded")
            base_name = self.name(idx)[:128]
            host = nodes[idx] = {**node, "children": list(node.get("children", []))}
            del host["mesh"]
            host.pop("weights", None)
            extra = {k: v for k, v in node["extensions"].items() if k != ext}
            if extra:
                host["extensions"] = extra
            else:
                del host["extensions"]
            self.notices.append(f"{base_name}: expanded {count} GPU instances as shared mesh nodes")
            for channel in sorted(rows.keys() - kinds.keys()):
                self.notices.append(f"{base_name}: instance attribute {channel} kept in snapshot only")
            for k in range(count):
                instance = {"name": f"{base_name}.instance{k + 1}", "mesh": node["mesh"]}
                if "weights" in node:
                    instance["weights"] = node["weights"]
                for field in kinds:
                    if field in rows:
                        instance[field.lower()] = rows[field][k]
                self.instances[idx, k] = len(nodes)
                host["children"].append(len(nodes))
                nodes.append(instance)

    @classmethod
    def load(cls, path):
        raw = read(path)
        if path.suffix.lower() == ".glb":
            doc, chunk = chunks(raw)
            if (
                chunk
                and len(doc["buffers"]) == 1
                and "uri" not in doc["buffers"][0]
                and all("uri" not in im for im in doc.get("images", []))
            ):
                return cls._standalone(raw, doc, chunk)
        elif path.suffix.lower() == ".gltf":
            doc, chunk = decode(raw), None
        else:
            raise ValueError("expected .gltf or .glb")
        notices = []
        if len(doc.get("buffers", [])) > 1:
            notices.append(
                "Multiple buffers merged. Original per-buffer metadata is not in the packed copy"
            )
        binary, resources = pack_resources(doc, chunk, path.parent)
        return cls(
            doc,
            binary,
            resources=resources,
            original=raw,
            source=path.suffix.lower()[1:],
            notices=notices,
        )

    @classmethod
    def from_glb(cls, raw):
        doc, binary = chunks(raw)
        return cls._standalone(raw, doc, binary)

    @classmethod
    def _standalone(cls, raw, doc, binary):
        require(
            binary is not None
            and len(doc["buffers"]) == 1
            and "uri" not in doc["buffers"][0]
            and all("uri" not in im for im in doc.get("images", [])),
            "expected a self-contained GLB",
        )
        n = integer(doc["buffers"][0]["byteLength"], 1)
        require(n <= len(binary) <= n + 3, "GLB byteLength mismatch")
        require(len(doc.get("images", [])) <= 2048, "too many images")
        for view in doc.get("bufferViews", []):
            require(
                "EXT_meshopt_compression" not in view.get("extensions", {}),
                "decode meshopt before import",
            )
            require(
                view["buffer"] == 0
                and integer(view.get("byteOffset", 0)) + integer(view["byteLength"], 1) <= n,
                "bufferView exceeds declared buffer",
            )
        model = cls(doc, binary[:n], original=raw)
        model.verbatim = True
        return model

    def snapshot(self):
        # A standalone source GLB is already a snapshot. Avoid reserializing its
        # JSON, padding, extras, extension declarations or original buffer name.
        return self.original if self.verbatim else glb(self.snapshot_doc, self.binary)

    def get(self, key, index):
        return at(self.doc.get(key), index, key)

    def view(self, i):
        v = self.get("bufferViews", i)
        start, n = integer(v.get("byteOffset", 0)), integer(v["byteLength"], 1)
        require(v["buffer"] == 0 and start + n <= len(self.binary), "bufferView out of bounds")
        return memoryview(self.binary)[start : start + n]

    def image(self, i):
        info = self.get("images", i)
        raw = bytes(self.view(info["bufferView"]))
        require(image_type(raw) == info["mimeType"], f"image {i}: mimeType mismatch")
        return raw

    def _decode_rows(self, area, count, ct, width):
        code = COMPONENTS[ct]
        row = struct.Struct("<" + code * width)
        view = self.view(area["bufferView"])
        info = self.get("bufferViews", area["bufferView"])
        stride = integer(info.get("byteStride", row.size), row.size, 252)
        offset = integer(area.get("byteOffset", 0))
        require(
            offset + (count - 1) * stride + row.size <= len(view)
            and stride % struct.calcsize(code) == 0,
            "accessor exceeds view or has invalid stride",
        )
        return [row.unpack_from(view, offset + i * stride) for i in range(count)]

    def rows(self, i, kind=None):
        acc = self.get("accessors", i)
        require(kind is None or acc["type"] == kind, f"accessor {i}: expected {kind}")
        if i in self.cache:
            return self.cache[i]
        ct = acc["componentType"]
        require(ct in COMPONENTS and acc["type"] in WIDTHS, "unsupported accessor")
        width = WIDTHS[acc["type"]]
        require(
            not (acc["type"] in ("MAT2", "MAT3") and ct != 5126),
            "packed integer matrices are unsupported",
        )
        count = integer(acc["count"], 1, MAX_ROWS)
        self._values += count * width
        require(self._values <= MAX_VALUES, "decoded accessor budget exceeded")
        if "bufferView" in acc:
            data = self._decode_rows(acc, count, ct, width)
        else:
            require("sparse" in acc, "accessor has no data")
            data = [(0,) * width] * count
        if "sparse" in acc:
            sparse = acc["sparse"]
            n = integer(sparse["count"], 1, count)
            idx = sparse["indices"]
            require(idx["componentType"] in (5121, 5123, 5125), "invalid sparse index type")
            ids = self._decode_rows(idx, n, idx["componentType"], 1)
            rows = self._decode_rows(sparse["values"], n, ct, width)
            last = -1
            for (j,), row in zip(ids, rows):
                require(last < j < count, "unordered or invalid sparse index")
                data[j], last = row, j
        if acc.get("normalized", False):
            require(ct in (5120, 5121, 5122, 5123), "invalid normalized accessor")
            maximum = {5120: 127, 5121: 255, 5122: 32767, 5123: 65535}[ct]
            data = [tuple(max(-1, x / maximum) for x in row) for row in data]
        if ct == 5126:
            require(all(math.isfinite(x) for row in data for x in row), f"nonfinite accessor {i}")
        self.cache[i] = data
        return data

    def _walk(self):
        nodes = self.doc["nodes"]
        require(isinstance(nodes, list) and len(nodes) <= MAX_PARTS, "too many glTF nodes")
        for i, node in enumerate(nodes):
            for child in node.get("children", []):
                at(nodes, child, "child node")
                require(child not in self.parent, "node has multiple parents")
                self.parent[child] = i
        for i in range(len(nodes)):
            current, count = i, 0
            while current in self.parent:
                count += 1
                require(count <= 128, "cycle or excessive node hierarchy depth")
                current = self.parent[current]
        if self.doc.get("scenes"):
            roots = self.get("scenes", self.doc.get("scene", 0)).get("nodes", [])
        else:
            roots = [i for i in range(len(nodes)) if i not in self.parent]
        require(all(i not in self.parent for i in roots), "scene root has a parent")
        stack = [(i, IDENTITY) for i in reversed(roots)]
        triangles = vertices = 0
        while stack:
            i, parent = stack.pop()
            node = self.get("nodes", i)
            require(i not in self.world, "duplicate scene node")
            world = vector(product(parent, matrix(node)), 16)
            self.world[i] = world
            stack.extend((c, world) for c in reversed(node.get("children", [])))
            if "mesh" not in node:
                continue
            mesh = self.get("meshes", node["mesh"])
            for slot, primitive in enumerate(mesh["primitives"]):
                key = (node["mesh"], slot)
                if key not in self._geometry:
                    self._geometry[key] = self.geometry(primitive)
                positions, faces = self._geometry[key]
                triangles += len(faces)
                vertices += len(positions)
                require(
                    triangles <= MAX_TRIANGLES and vertices <= MAX_ROWS and len(self.parts) < MAX_PARTS,
                    "expanded glTF scene exceeds geometry budget",
                )
                self.parts.append((i, slot, primitive, positions, faces))
        require(self.parts, "no triangle mesh in default scene")
        self.triangles = triangles

    def geometry(self, primitive):
        attrs = primitive["attributes"]
        require(
            "KHR_draco_mesh_compression" not in primitive.get("extensions", {}),
            "decode Draco before import",
        )
        pos = self.rows(attrs["POSITION"], "VEC3")
        for name, acc in attrs.items():
            kind = {"NORMAL": "VEC3", "TANGENT": "VEC4"}.get(name)
            if name.startswith("TEXCOORD_"):
                kind = "VEC2"
            if name.startswith(("JOINTS_", "WEIGHTS_")):
                kind = "VEC4"
            require(len(self.rows(acc, kind)) == len(pos), f"mismatched {name} attribute length")
        if "indices" in primitive:
            i = primitive["indices"]
            a = self.get("accessors", i)
            require(
                a["componentType"] in (5121, 5123, 5125) and not a.get("normalized"),
                "expected unsigned integer indices",
            )
            ids = [row[0] for row in self.rows(i, "SCALAR")]
            require(max(ids) < len(pos), "index outside POSITION array")
        else:
            ids = range(len(pos))
        mode = primitive.get("mode", 4)
        require(len(ids) >= 3 and mode in (4, 5, 6), "only triangles, strips and fans are supported")
        require(
            (len(ids) // 3 if mode == 4 else len(ids) - 2) <= MAX_TRIANGLES,
            "primitive exceeds triangle budget",
        )
        if mode == 4:
            require(len(ids) % 3 == 0, "partial triangle")
            faces = list(zip(ids[::3], ids[1::3], ids[2::3]))
        elif mode == 5:
            faces = [
                (a, b, c)
                for j in range(len(ids) - 2)
                for a, b, c in ((ids[j + (j % 2)], ids[j + 1 - (j % 2)], ids[j + 2]),)
                if a != b and b != c and a != c
            ]
        else:
            faces = [(ids[0], ids[j], ids[j + 1]) for j in range(1, len(ids) - 1)]
        if "material" in primitive:
            self.get("materials", primitive["material"])
        return pos, faces

    def name(self, i):
        node = self.get("nodes", i)
        name = (
            node.get("name")
            or (self.get("meshes", node["mesh"]).get("name") if "mesh" in node else None)
            or f"Node{i}"
        )
        require(isinstance(name, str) and len(name) <= 1024, "invalid or excessive model name")
        return name

    def influences(self, primitive, skin):
        attrs = primitive["attributes"]
        joints = self.get("skins", skin)["joints"]
        tables = []
        for key in sorted(attrs):
            if key.startswith("JOINTS_"):
                weight = "WEIGHTS_" + key[7:]
                require(weight in attrs and len(tables) < 4, "missing or excessive weight sets")
                tables.append((self.rows(attrs[key]), self.rows(attrs[weight])))
        require(tables, "skin missing joint or weight attributes")
        for k in range(len(tables[0][0])):
            assigned = defaultdict(float)
            for joints_data, weights in tables:
                for j, w in zip(joints_data[k], weights[k]):
                    require(
                        type(j) is int and 0 <= j < len(joints) and 0 <= w <= 1, "invalid skin weight"
                    )
                    if w:
                        assigned[joints[j]] += w
            total = sum(assigned.values())
            require(abs(total - 1) <= 0.01, "skin weights do not sum to one")
            yield {j: w / total for j, w in assigned.items()}

    def skin_matrices(self, index):
        """Bind-space transforms for the default joint pose, in the glTF basis."""
        if index not in self._skin_matrices:
            skin = self.get("skins", index)
            joints = skin["joints"]
            require(1 <= len(joints) <= 1024 and len(set(joints)) == len(joints), "invalid skin joints")
            require(all(j in self.world for j in joints), "joint outside active scene")
            inverse = [IDENTITY] * len(joints)
            if "inverseBindMatrices" in skin:
                rows = self.rows(skin["inverseBindMatrices"], "MAT4")
                require(len(rows) == len(joints), "inverse bind count mismatch")
                inverse = map(transpose, rows)
            self._skin_matrices[index] = {j: product(self.world[j], b) for j, b in zip(joints, inverse)}
        return self._skin_matrices[index]

    def skinned_points(self, index, positions, weights):
        matrices = self.skin_matrices(index)
        for p, group in zip(positions, weights, strict=True):
            point = (0.0, 0.0, 0.0)
            for joint, weight in group.items():
                point = add(point, mul(transform(matrices[joint], p), weight))
            yield zup(point)

    def world_points(self, index, primitive, positions):
        skin = self.get("nodes", index).get("skin")
        if skin is None:
            return (zup(transform(self.world[index], p)) for p in positions)
        return self.skinned_points(skin, positions, self.influences(primitive, skin))

    def extent(self):
        return bounds(
            p for i, _, prim, positions, _ in self.parts for p in self.world_points(i, prim, positions)
        )

    def animations(self):
        result = []
        channels = 0
        for i, clip in enumerate(self.doc.get("animations", [])):
            tracks = []
            for channel in clip["channels"]:
                sampler = at(clip["samplers"], channel["sampler"], "animation sampler")
                t = self.rows(sampler["input"], "SCALAR")
                channels += len(t)
                require(
                    channels <= MAX_ROWS and t[0][0] >= 0 and all(a < b for a, b in zip(t, t[1:])),
                    "animation keys out of order or budget exceeded",
                )
                key = channel["target"]
                node = key.get("node")
                if node is not None:
                    self.get("nodes", node)
                mode = sampler.get("interpolation", "LINEAR")
                path = key["path"]
                values = self.rows(
                    sampler["output"],
                    {"rotation": "VEC4", "translation": "VEC3", "scale": "VEC3"}.get(path),
                )
                require(
                    path == "weights" or len(values) == len(t) * (3 if mode == "CUBICSPLINE" else 1),
                    "animation input/output length mismatch",
                )
                tracks.append((node, path, mode, [row[0] for row in t], values))
            require(tracks, "empty animation")
            extras = clip.get("extras")
            loop = isinstance(extras, dict) and extras.get("loop") is True
            result.append((clip.get("name") or f"Clip{i}", loop, tracks))
        return result


class Writer:
    """Build a standard self-contained glTF snapshot from indexed triangle data."""

    def __init__(self):
        self.document = {
            "asset": {"version": "2.0", "generator": "JoltCAD interchange"},
            "scene": 0,
            "scenes": [{"nodes": []}],
            "nodes": [],
            "meshes": [],
            "accessors": [],
            "bufferViews": [],
        }
        self.data = bytearray()

    def view(self, data, target=None):
        views = self.document["bufferViews"]
        desc = {"buffer": 0, "byteOffset": len(self.data), "byteLength": len(data)}
        if target:
            desc["target"] = target
        require(len(self.data) + len(data) <= FILE_MAX, "snapshot exceeds 128 MiB")
        self.data.extend(pad(data))
        views.append(desc)
        return len(views) - 1

    def accessor(self, data, kind, component=5126, extent=False, target=34962):
        accs = self.document["accessors"]
        row = struct.Struct("<" + COMPONENTS[component] * WIDTHS[kind])
        values = bytearray(len(data) * row.size)
        for i, v in enumerate(data):
            row.pack_into(values, i * row.size, *v)
        info = {
            "bufferView": self.view(values, target),
            "type": kind,
            "componentType": component,
            "count": len(data),
        }
        if extent:
            info["min"], info["max"] = bounds(row.iter_unpack(values))
        accs.append(info)
        return len(accs) - 1

    def primitive(self, positions, triangles, uv=None, normals=None, material=None, colors=None):
        attrs = {"POSITION": self.accessor(positions, "VEC3", extent=True)}
        if uv:
            attrs["TEXCOORD_0"] = self.accessor(uv, "VEC2")
        if normals:
            attrs["NORMAL"] = self.accessor(normals, "VEC3")
        if colors:
            attrs["COLOR_0"] = self.accessor(colors, "VEC4")
        indices = [(v,) for tri in triangles for v in tri]
        item = {
            "attributes": attrs,
            "indices": self.accessor(
                indices, "SCALAR", 5123 if len(positions) <= 65535 else 5125, target=34963
            ),
        }
        if material is not None:
            item["material"] = material
        return item

    def node(self, name, primitives=None, **kwargs):
        nodes = self.document["nodes"]
        info = {"name": name, **kwargs}
        if primitives:
            info["mesh"] = len(self.document["meshes"])
            self.document["meshes"].append({"name": name, "primitives": primitives})
        self.document["scenes"][0]["nodes"].append(len(nodes))
        nodes.append(info)
        return len(nodes) - 1

    def texture(self, data):
        images, textures = (self.document.setdefault(k, []) for k in ("images", "textures"))
        images.append({"mimeType": image_type(data), "bufferView": self.view(data)})
        textures.append({"source": len(images) - 1})
        return {"index": len(textures) - 1}

    def model(self, **kwargs):
        self.document["buffers"] = [{"byteLength": len(self.data)}]
        return Model(self.document, bytes(self.data), **kwargs)
