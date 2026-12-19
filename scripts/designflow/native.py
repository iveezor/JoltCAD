"""Isolated native compilation, GLB audits and fixed-camera review. Never use MCP."""

from __future__ import annotations

from collections import OrderedDict
import hashlib
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import tempfile

from .images import decode
from .values import COMMAND_LIMIT, Error, digest, encoded, native_id, require


def read_file(path, limit):
    require(path.is_file() and not path.is_symlink(), f"expected a regular input file {path}", "file")
    with path.open("rb") as file:
        data = file.read(limit + 1)
    require(len(data) <= limit, f"{path.name} exceeds {limit} bytes", "limit")
    return data


def default_engine():
    root = Path(__file__).resolve().parents[2]
    for key in ("JOLTCAD_BIN", "JOLTCAD"):
        if os.getenv(key):
            return Path(os.environ[key])
    for path in (
        "target/release/joltcad",
        "target/release/joltcad.exe",
        "joltcad-cli.exe",
        "JoltCAD.app/Contents/MacOS/JoltCAD",
        "JoltCAD.app/Contents/MacOS/joltcad",
        "joltcad",
    ):
        if (root / path).is_file():
            return root / path
    raise Error("engine", "point --engine at the installed JoltCAD executable")


def _glb_parts(data, graph):
    """Read only packed accessors produced by this invocation of the local JoltCAD exporter."""
    require(
        data[:4] == b"glTF" and struct.unpack_from("<II", data, 4) == (2, len(data)),
        "unexpected GLB header",
        "native",
    )
    n = struct.unpack_from("<I", data, 12)[0]
    meta = json.loads(data[20 : 20 + n])
    binary = memoryview(data)[28 + n :]

    def accessor(i):
        a = meta["accessors"][i]
        v = meta["bufferViews"][a["bufferView"]]
        dims = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4}[a["type"]]
        stride = dims * {5121: 1, 5123: 2, 5125: 4, 5126: 4}[a["componentType"]]
        require(v.get("byteStride", stride) == stride, "unexpected interleaved native accessor")
        start = v.get("byteOffset", 0) + a.get("byteOffset", 0)
        result = binary[start : start + a["count"] * stride]
        require(len(result) == a["count"] * stride, "truncated native accessor", "native")
        return result

    limits = graph.doc["limits"]
    seams = {name for k in limits.get("locks", {}).get("seams", []) for name in graph.names(k)}
    parts = {}
    for node in meta["nodes"]:
        if "mesh" not in node:
            continue
        name = node["name"]
        require(
            name in graph.owners and name not in parts,
            f"no unique recipe owner for native mesh {name}",
            "native",
        )
        owner = graph.owners[name]
        identity = (1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1)
        matrix = node.get("matrix", identity)
        fingerprint = hashlib.sha256(encoded(matrix))
        bounds_min, bounds_max = [float("inf")] * 3, [-float("inf")] * 3
        seam_verts = {}
        tris = 0
        for prim in meta["meshes"][node["mesh"]]["primitives"]:
            attrs = prim["attributes"]
            tris += meta["accessors"][prim["indices"]]["count"] // 3
            for key, i in sorted({**attrs, "index": prim["indices"]}.items()):
                fingerprint.update(key.encode("ascii"))
                fingerprint.update(accessor(i))
            xyz = struct.iter_unpack("<fff", accessor(attrs["POSITION"]))
            uv = struct.iter_unpack("<ff", accessor(attrs["TEXCOORD_0"])) if name in seams else None
            m = matrix
            for x, y, z in xyz:
                # Undo glTF's Y-up basis after applying the actual exported world transform.
                p = (
                    m[0] * x + m[4] * y + m[8] * z + m[12],
                    -m[2] * x - m[6] * y - m[10] * z - m[14],
                    m[1] * x + m[5] * y + m[9] * z + m[13],
                )
                for j, value in enumerate(p):
                    if value < bounds_min[j]:
                        bounds_min[j] = value
                    if value > bounds_max[j]:
                        bounds_max[j] = value
                if uv is not None:
                    seam_verts.setdefault(p, set()).add(next(uv))
        mat = graph.products[owner].materials[name]
        data = {
            "geometry": fingerprint.hexdigest(),
            "material": mat,
            "finish": graph.products[mat].source_hash if mat != "default" else "default",
            "bounds": [bounds_min, bounds_max],
            "tris": tris,
            "owner": owner,
            "joint": graph.features[owner].get("joint"),
        }
        if name in seams:
            locations = sorted(p for p, uvs in seam_verts.items() if len(uvs) > 1)
            data.update(seams=digest(locations), seam_count=len(locations))
        parts[name] = data
    require(graph.owners.keys() == parts.keys(), "native export omitted named results", "native")
    return parts


class Engine:
    """Bounded process-local caches. Each command uses a private disposable directory."""

    def __init__(self, binary=None):
        self.binary = Path(binary or default_engine()).absolute()
        require(
            self.binary.is_file()
            and self.binary.name.lower() in ("joltcad", "joltcad.exe", "joltcad-cli.exe"),
            "use --engine with a trusted local JoltCAD executable",
            "engine",
        )
        with self.binary.open("rb") as handle:
            magic = handle.read(4)
        require(
            magic.startswith(b"MZ")
            or magic
            in (
                b"\x7fELF",
                b"\xcf\xfa\xed\xfe",
                b"\xfe\xed\xfa\xcf",
                b"\xca\xfe\xba\xbe",
                b"\xca\xfe\xba\xbf",
            ),
            "select the compiled native CLI, shell scripts and build launchers are excluded",
            "engine",
        )
        self.temp = tempfile.TemporaryDirectory(prefix="jolt-design-")
        self.path = Path(self.temp.name)
        self.caches = {"audit": OrderedDict(), "rgb": OrderedDict(), "mask": OrderedDict()}
        self.starts = self.hits = 0
        self.reset_budget()

    def reset_budget(self):
        self.calls_left = 256
        self.pixels_left = 128 << 20

    def close(self):
        self.temp.cleanup()

    def call(self, *args, stdin=None, graph=None):
        require(self.calls_left > 0, "native work limit, split the request into smaller batches", "limit")
        self.calls_left -= 1
        self.starts += 1
        try:
            result = subprocess.run(
                [str(self.binary), *args],
                input=stdin or b"",
                cwd=self.path,
                capture_output=True,
                timeout=45,
                env={**os.environ, "RAYON_NUM_THREADS": "2"},
            )
        except subprocess.TimeoutExpired as exc:
            raise Error("timeout", "JoltCAD exceeded the 45 s process limit") from exc
        if result.returncode:
            text = result.stderr[:1000].decode("utf-8", "replace").strip()
            detail = {}
            if graph and (m := re.search(r"command (\d+) ", text)):
                index = int(m.group(1))
                detail["command"] = index
                if key := graph.command_owner(index):
                    detail["feature"] = key
            over = re.search(r"over_budget=(\d+)", text)
            if over and int(over.group(1)):
                raise Error("budget", text, excess=int(over.group(1)), **detail)
            raise Error("native", text or "JoltCAD did not complete", **detail)
        return result.stdout[:2048].decode("utf-8", "replace").strip()

    def cached(self, group, key, make, capacity):
        cache = self.caches[group]
        if key in cache:
            cache.move_to_end(key)
            self.hits += 1
        else:
            cache[key] = make()
            if len(cache) > capacity:
                cache.popitem(last=False)
        return cache[key]

    def build(self, graph, mode="audit"):
        with tempfile.TemporaryDirectory(dir=self.path) as folder:
            scene = Path(folder) / "Scene.forge"
            result = self.call("build", scene, "-", stdin=graph.source, graph=graph)
            if mode == "forge":
                return read_file(scene, COMMAND_LIMIT)
            target = scene.with_suffix(".glb")
            self.call("export", scene, target, graph=graph)
            raw = read_file(target, 128 << 20)
            if mode == "glb":
                return raw
            try:
                parts = _glb_parts(raw, graph)
            except (KeyError, StopIteration, IndexError, struct.error) as exc:
                raise Error("native", "unsupported packed JoltCAD GLB layout") from exc
            total = sum(p["tris"] for p in parts.values())
            stats = re.search(r"(\d+) objects (\d+) tris", result)
            require(
                stats and int(stats.group(1)) == len(parts) and int(stats.group(2)) == total,
                "native GLB triangle or object count mismatch",
                "native",
            )
            return {
                "parts": parts,
                "triangles": total,
                "geometry": digest({n: p["geometry"] for n, p in parts.items()}),
                "materials": digest({n: [p["material"], p["finish"]] for n, p in parts.items()}),
                "source": digest(graph.source),
            }

    def audit(self, graph):
        return self.cached(
            "audit",
            digest([digest(graph.source), graph.doc["limits"].get("locks")]),
            lambda: self.build(graph),
            6,
        )

    def patch(self, old, target):
        """Prove a local native edit on a disposable copy of the exact exported base."""
        changes = [k for k, p in target.products.items() if old.products[k].lines != p.lines]
        require(changes, "no native command changes", "empty")
        remove, add = [], []
        for key in changes:
            kind, a, b = target.kinds[key], old.products[key], target.products[key]
            require(
                kind not in ("joint", "clip") and not (kind == "material" and not b.lines),
                "this resource needs a new full export",
                "snapshot",
                feature=key,
            )
            previous = [s for s in a.lines if not s.startswith("light ")]
            current = [s for s in b.lines if not s.startswith("light ")]
            left_light = [s for s in a.lines if s.startswith("light ")]
            right_light = [s for s in b.lines if s.startswith("light ")]
            if current[: len(previous)] == previous:
                add.extend(current[len(previous) :])
            else:
                # Delete only this feature's exact outputs. Mirrored native results
                # are snapshots, so they need regeneration along with their source.
                remove.extend("delete " + n for n in a.materials)
                add.extend(current)
            if left_light != right_light:
                remove.extend("unfx " + name for name in a.lights)
                add.extend(right_light)
        batch = (
            "\n".join([*reversed(remove), *add, "require " + str(target.doc["limits"]["triangles"])]) + "\n"
        ).encode("ascii")
        require(
            len(batch) <= 65536,
            "edit exceeds a single native batch, export a full snapshot",
            "snapshot",
            command_bytes=len(batch),
        )
        with tempfile.TemporaryDirectory(dir=self.path) as folder:
            scene = Path(folder) / "Base.forge"
            result = self.call("build", scene, "-", stdin=old.source)
            rev = re.search(r"created_rev=([0-9a-f]{16})", result)
            require(rev, "missing native revision", "native")
            self.call("run", scene, "--rev", rev[1], "-", stdin=batch)
            glb = scene.with_suffix(".glb")
            self.call("export", scene, glb)
            require(
                read_file(glb, 128 << 20) == self.build(target, "glb"),
                "local GLB differs, export a full snapshot",
                "snapshot",
            )
            for index, view in enumerate(target.cameras):
                png = Path(folder) / f"Frame{index}.png"
                self.call("render", scene, png, view)
                require(
                    decode(read_file(png, 8 << 20)) == self.render(target, view),
                    "local camera frame differs, export a full snapshot",
                    "snapshot",
                    view=view,
                )
        return batch, {"native_rev": rev[1], "changed": changes, "verified": ["glb", *target.cameras]}

    def render(self, graph, view, paint=(), ink=None):
        require(view in graph.cameras, f"unknown fixed view {view}", "view")
        # Only graph-generated commands and checked names go to the native reader.
        extra = ""
        if paint:
            extra = f"lighting classic\nmat DFMaskWhite {ink} 0 .8\n"
            extra += "".join(f"paint {native_id(key)} DFMaskWhite\n" for key in paint)
        source = graph.source
        if paint:
            # Local lights can saturate the receiver, which would make a black
            # and white colour probe undercount otherwise visible geometry.
            source = b"".join(
                row for row in source.splitlines(keepends=True) if not row.startswith(b"light ")
            )
        source += extra.encode("ascii")
        require(len(source) <= COMMAND_LIMIT, "selection pass exceeds native size", "limit")

        def make():
            w, h = graph.doc["views"][view]["size"]
            require(w * h <= self.pixels_left, "review pixel limit, split the request", "limit")
            self.pixels_left -= w * h
            with tempfile.TemporaryDirectory(dir=self.path) as folder:
                scene = Path(folder) / "Frame.forge"
                scene.write_bytes(source)
                image = scene.with_suffix(".png")
                self.call("render", scene, image, view, graph=graph)
                return decode(read_file(image, 8 << 20))

        return make() if paint else self.cached("rgb", (digest(source), view), make, 6)

    def mask(self, graph, view, names):
        targets = sorted(set(names).intersection(graph.owners))
        require(view in graph.cameras, f"unknown fixed view {view}", "view")
        if not targets:
            w, h = graph.doc["views"][view]["size"]
            return bytes(w * h)

        def make():
            black = self.render(graph, view, targets, "000000").data
            white = self.render(graph, view, targets, "FFFFFF").data
            return bytes(abs(black[i] - white[i]) > 5 for i in range(0, len(black), 3))

        silhouette = b"\n".join(
            row.rsplit(b" :", 1)[0]
            for row in graph.source.splitlines()
            if not row.startswith((b"mat ", b"paint ", b"light ", b"lighting ", b"camera ", b"require "))
        )
        key = (digest(silhouette), graph.cameras[view], tuple(targets))
        return self.cached("mask", key, make, 12)
