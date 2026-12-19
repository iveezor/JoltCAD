"""Two-phase conversion from a complete glTF snapshot into closed, named JoltCAD parts."""

from __future__ import annotations

from collections import defaultdict
from io import BytesIO
import re
import struct

from .common import (
    RECIPE_MAX,
    MIB,
    build,
    digest,
    directory,
    encode,
    engine,
    finite,
    number,
    require,
    run,
    vector,
    write,
    write_json,
    xyz,
)
from .geometry import (
    IDENTITY,
    add,
    basis,
    cross,
    decompose,
    dot,
    length,
    matrix,
    mul,
    sub,
    transform,
    unit,
    zup,
)
from .gltf import MAX_PIXELS, load_image
from .rig import Rig


def srgb(rgb):
    def convert(x):
        require(0 <= x <= 1, "color factor outside 0..1")
        return round((12.92 * x if x <= 0.0031308 else 1.055 * x ** (1 / 2.4) - 0.055) * 255)

    return "".join(f"{convert(c):02X}" for c in rgb)


def f32(p):
    fmt = "<" + str(len(p)) + "f"
    return struct.unpack(fmt, struct.pack(fmt, *p))


def triangulated(points, triangles, uv, thickness, name, note):
    """Weld only for auditing. Preserve UV splits and front faces when adding a shell."""
    points = list(map(f32, points))
    faces = list(triangles)
    edges = {}
    normals = defaultdict(lambda: (0.0, 0.0, 0.0))
    for face in faces:
        a, b, c = (points[j] for j in face)
        n = cross(sub(b, a), sub(c, a))
        require(length(n) > 1e-20, f"{name}: collapsed triangle")
        for j, k in zip(face, (*face[1:], face[0])):
            p, q = points[j], points[k]
            normals[p] = add(normals[p], n)
            pair = (min(p, q), max(p, q))
            if pair not in edges:
                edges[pair] = (j, k)
            else:
                other = edges[pair]
                require(
                    other is not None and points[other[0]] == q,
                    f"{name}: nonmanifold or inconsistent winding",
                )
                edges[pair] = None
    border = [edge for edge in edges.values() if edge is not None]
    uv = list(map(f32, uv)) if uv else [None] * len(points)
    if border:
        require(
            thickness > 0,
            f"{name}: {len(border)} open edges. Set --shell-mm explicitly or keep the snapshot",
        )
        n = len(points)
        require(
            n * 2 + 2 * len(faces) + 2 * len(border) <= 65535, f"{name}: shell exceeds native mesh limit"
        )
        points.extend(
            [f32(sub(p, mul(unit(normals[p]), thickness))) if p in normals else p for p in points]
        )
        uv += uv.copy()
        faces.extend([(a + n, c + n, b + n) for a, b, c in faces])
        for a, b in border:
            faces.extend(((b, a, a + n), (b, a + n, b + n)))
        note(
            name,
            "open edges",
            f"inward shell {number(thickness * 1000)} mm. Inspect overlaps and thickness",
        )
    index, corrected, vertices = {}, [], []
    repairs = 0
    for face in faces:
        tex = [uv[i] for i in face]
        if None in tex or (tex[1][0] - tex[0][0]) * (tex[2][1] - tex[0][1]) == (
            tex[1][1] - tex[0][1]
        ) * (tex[2][0] - tex[0][0]):
            tex = [(0.0, 0.0), (0.0, 1.0), (1.0, 0.0)]
            repairs += 1
        tri = []
        for i, st in zip(face, tex):
            row = (*points[i], *st)
            if row not in index:
                index[row] = len(vertices)
                vertices.append(row)
            tri.append(index[row])
        corrected.append(tri)
    if repairs:
        note(name, "TEXCOORD_0", f"generated per-face UVs on {repairs} missing or collapsed triangles")
    require(
        4 <= len(vertices) and len(vertices) + len(corrected) < 65536,
        f"{name}: native mesh requires 4+ vertices and at most 65,535 vertices plus faces",
    )
    return " ".join([*(xyz(v) for v in vertices), "/", *(",".join(map(str, f)) for f in corrected)])


class Plan:
    def __init__(self, model, shell_mm=0, cages=False, finishes=False, exact_weights=False):
        self.cages, self.finishes = cages, finishes
        self.exact_weights = exact_weights
        self.pinned = {}
        require(
            not cages or not shell_mm, "choose --cages for open sheets or --shell-mm for closed meshes"
        )
        self.model, self.shell = model, finite(shell_mm, 1000) / 1000
        require(self.shell >= 0, "--shell-mm must be nonnegative")
        self.snapshot = model.snapshot()
        self.names = defaultdict(set)
        self.next_suffix = {}
        self.names["material"].add("default")
        self.losses, self.parts, self.blockers = [], [], []
        self.seen_losses = set()
        self.materials, self.images, self.generated = {}, {}, {}
        self.material_lines, self.geometry = [], []
        self.pixels = self.bytes = 0
        self.journal = None
        self.metadata()
        try:
            self.prepare()
        except ValueError as exc:
            self.blockers.append(str(exc))
        self.report = self.result()

    def name(self, original, group):
        require(isinstance(original, str), "expected a text name")
        prefix = re.sub("[^A-Za-z0-9_.-]", "_", original)[:54]
        if prefix in ("", "-", ".", ".."):
            prefix = group
        count = self.next_suffix.get((group, prefix), 1)
        label = prefix if count == 1 else f"{prefix}.{count}"
        while label in self.names[group]:
            count += 1
            label = f"{prefix}.{count}"
        self.names[group].add(label)
        self.next_suffix[group, prefix] = count + 1
        if label != original:
            self.loss(original, group, f"renamed to {label}")
        return label

    def loss(self, scope, channel, change):
        key = (scope, channel, change)
        if key not in self.seen_losses:
            require(len(self.losses) < 65536, "excessive loss report")
            self.seen_losses.add(key)
            self.losses.append({"scope": scope, "channel": channel, "change": change})

    def metadata(self):
        model, doc = self.model, self.model.doc
        for title in model.notices:
            self.loss(model.source, "source conversion", title)
        if len(doc.get("scenes", [])) > 1:
            self.loss("scene", "scenes", "only the default scene is edited")
        if len(model.world) < len(doc["nodes"]):
            self.loss("scene", "unreferenced nodes", "outside active scene, preserved in snapshot")
        if doc.get("cameras"):
            self.loss("scene", "cameras", "kept in snapshot only")
        used = {p["material"] for _, _, p, *_ in model.parts if "material" in p}
        for index in set(range(len(doc.get("materials", [])))) - used:
            self.loss(f"materials[{index}]", "unused material", "kept in snapshot only")
        for key in ("scenes", "buffers", "bufferViews", "accessors", "samplers"):
            for i, v in enumerate(doc.get(key, [])):
                for attr in ("extensions", "extras"):
                    if attr in v:
                        self.loss(f"{key}[{i}]", attr, "custom data preserved in snapshot only")
        for key in ("extras", "extensions", "copyright"):
            if key in doc["asset"]:
                self.loss("asset", key, "preserved in snapshot only")
        from .finishes import FIELDS

        for ext in sorted(set(doc.get("extensionsUsed", []) + doc.get("extensionsRequired", []))):
            if self.finishes and ext in FIELDS:
                continue
            self.loss("scene", ext, "extension metadata is preserved in snapshot only")
        for scope in ("nodes", "meshes", "materials", "textures", "images", "skins", "animations"):
            for i, item in enumerate(doc.get(scope, [])):
                for key in ("extras", "extensions", "weights"):
                    if key in item:
                        props = item[key]
                        if isinstance(props, dict) and key == "extras":
                            kept = {
                                "animations": {"loop"},
                                "materials": {"joltSubsurface", "joltMaterialId"},
                                "nodes": {"joltSheet"} if self.cages else set(),
                            }
                            if self.finishes:
                                kept["materials"].update(("joltDetail", "joltMedium"))
                            if not set(props) - kept.get(scope, set()):
                                continue
                        if key == "extensions" and self.finishes and scope == "materials":
                            continue
                        self.loss(f"{scope}[{i}]", key, "custom data preserved in snapshot only")
        if doc.get("extras"):
            self.loss("scene", "extras", "custom document metadata kept in snapshot only")
        for mesh_index, mesh in enumerate(doc.get("meshes", [])):
            if len(mesh["primitives"]) > 1 and not self.cages:
                self.loss(
                    f"mesh {mesh_index}", "material slots", "one named native part for each primitive"
                )
            for k, p in enumerate(mesh["primitives"]):
                if p.get("targets"):
                    self.loss(f"mesh {mesh_index}.{k}", "morph targets", "rest mesh only")
                for channel in ("extras", "extensions"):
                    if p.get(channel):
                        self.loss(f"mesh {mesh_index}.{k}", channel, "custom data kept in snapshot only")
                if p.get("mode", 4) != 4:
                    self.loss(f"mesh {mesh_index}.{k}", "primitive mode", "triangulated strip or fan")

    def save_image(self, image):
        file = BytesIO()
        image.save(file, format="PNG", compress_level=6)
        data = file.getvalue()
        name = f"Map-{digest(data)[:24]}.png"
        if name not in self.generated:
            self.bytes += len(data)
            require(self.bytes <= 256 * MIB, "generated textures exceed 256 MiB")
            self.generated[name] = data
        return name

    def texture(self, name, channel, ref, factors=None):
        model = self.model
        if ref.get("texCoord", 0) != 0 or ref.get("extensions"):
            self.loss(name, channel, "texture transform or alternate UV set replaced with TEXCOORD_0")
        if ref.get("scale", 1) != 1:
            self.loss(name, channel, "normal strength reset to one")
        tex = model.get("textures", ref["index"])
        if "sampler" in tex:
            sampler = model.get("samplers", tex["sampler"])
            if any(k in sampler for k in ("minFilter", "magFilter")) or any(
                sampler.get(k, 10497) != 10497 for k in ("wrapS", "wrapT")
            ):
                self.loss(name, channel, "sampler replaced by native filtering and repeat")
        if "source" not in tex:
            self.loss(name, channel, "texture has no PNG/JPEG fallback, left in snapshot only")
            return ("-", "-") if factors else "-"
        source = tex["source"]
        key = (source, factors)
        if key in self.images:
            return self.images[key]
        raw = model.image(source)
        image = load_image(raw)
        self.pixels += image.width * image.height
        require(self.pixels <= MAX_PIXELS, "image conversion exceeds pixel budget")
        if max(image.size) > 4096:
            image.thumbnail((4096, 4096))
            self.loss(name, channel, "resized to fit a 4096 px side")
        if "A" in image.getbands() or "transparency" in image.info:
            self.loss(name, channel, "alpha channel removed for native opaque material")
        if image.mode.startswith("I"):
            self.loss(name, channel, "16-bit channel reduced to 8 bits")
            image = image.point(lambda x: x * (1 / 257)).convert("L")
        image = image.convert("RGB")
        if factors:
            result = tuple(
                self.save_image(image.getchannel(k).point([round(x * f) for x in range(256)]))
                for k, f in zip(("G", "B"), factors)
            )
            if factors != (1.0, 1.0):
                self.loss(name, channel, "scalar multipliers baked into separate 8-bit linear maps")
        else:
            result = self.save_image(image)
        self.images[key] = result
        return result

    def material(self, i):
        if i in self.materials:
            return self.materials[i]
        require(len(self.materials) < 511, "native material limit")
        mat = self.model.get("materials", i) if i is not None else {}
        pbr = mat.get("pbrMetallicRoughness", {})
        rgb = vector(pbr.get("baseColorFactor", [1, 1, 1, 1]), 4)
        metal, rough = finite(pbr.get("metallicFactor", 1)), finite(pbr.get("roughnessFactor", 1))
        require(all(0 <= x <= 1 for x in (*rgb, metal, rough)), f"material {i}: invalid PBR scalar")
        # The native default is linear 0.65. It cannot be represented exactly
        # by a hex color, so reuse it for both named and legacy GLB exports.
        if (
            mat.get("name", "default") == "default"
            and set(mat) <= {"name", "pbrMetallicRoughness", "extras"}
            and set(pbr) <= {"baseColorFactor", "metallicFactor", "roughnessFactor"}
            and all(abs(x - 0.65) < 1e-7 for x in rgb[:3])
            and rgb[3] == 1
            and metal == 0
            and abs(rough - 0.48) < 1e-7
            and mat.get("extras", {}) in ({}, {"joltMaterialId": "default"})
        ):
            self.materials[i] = "default"
            return "default"
        name = self.name(mat.get("name") or ("Unassigned" if i is None else f"Material{i}"), "material")
        color = srgb(rgb[:3])

        def linear(channel):
            v = int(channel, 16) / 255
            return v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4

        if any(abs(linear(color[2 * k : 2 * k + 2]) - x) > 1e-6 for k, x in enumerate(rgb[:3])):
            self.loss(name, "baseColorFactor", "linear tint rounded to 8-bit sRGB")
        for k in ("occlusionTexture", "emissiveTexture", "emissiveFactor", "doubleSided", "alphaCutoff"):
            if self.finishes and k in ("emissiveTexture", "emissiveFactor", "alphaCutoff"):
                continue
            if mat.get(k):
                self.loss(name, k, "preserved in snapshot only")
        if not self.finishes and (mat.get("alphaMode", "OPAQUE") != "OPAQUE" or rgb[3] != 1):
            self.loss(name, "alphaMode", "native material is opaque")
        line = f"mat {name} {color} {number(metal)} {number(rough)}"
        if "baseColorTexture" in pbr:
            file = self.texture(name, "base color", pbr["baseColorTexture"])
            if file != "-":
                line += " " + file
        self.material_lines.append(line)
        normal, r, m = "-", "-", "-"
        if "normalTexture" in mat:
            normal = self.texture(name, "normal", mat["normalTexture"])
        if "metallicRoughnessTexture" in pbr:
            r, m = self.texture(
                name, "metallic-roughness", pbr["metallicRoughnessTexture"], (rough, metal)
            )
        if (normal, r, m) != ("-", "-", "-"):
            self.material_lines.append(f"maps {name} {normal} {r} {m}")
        extras = mat.get("extras", {})
        if isinstance(extras, dict) and "joltSubsurface" in extras:
            s = extras["joltSubsurface"]
            self.material_lines.append(
                f"subsurface {name} {number(s['weight'])} {number(s['radiusMeters'])} "
                + srgb(vector(s["tintLinear"]))
            )
        if self.finishes:
            from .finishes import apply

            apply(self, mat, name, rgb)
        self.materials[i] = name
        return name

    def prepare(self):
        rig = Rig(self)
        if self.cages:
            from .cages import create

            create(self, rig)
        else:
            self.closed(rig)
        lines = self.material_lines + self.geometry + rig.lines() + ["require"]
        journal = ("\n".join(lines) + "\n").encode()
        if len(journal) > RECIPE_MAX:
            self.blockers.append("journal exceeds 4 MiB, use smaller sections")
        if len(lines) > 65536:
            self.blockers.append("journal exceeds 65,536 commands")
        if not self.blockers:
            self.journal = journal

    def closed(self, rig):
        model = self.model
        shared = {}
        size = 0
        for i, slot, primitive, positions, faces in model.parts:
            node = model.get("nodes", i)
            mesh = model.get("meshes", node["mesh"])
            original = model.name(i)
            label = original if len(mesh["primitives"]) == 1 else f"{original}.slot{slot + 1}"
            name = self.name(label, "part")
            attrs = primitive["attributes"]
            mat = self.material(primitive.get("material"))
            info = {
                "node": i,
                "sourceName": original,
                "id": name,
                "parent": model.parent.get(i),
                "mesh": node["mesh"],
                "slot": slot,
                "material": mat,
                "attributes": sorted(attrs),
                "triangles": len(faces),
            }
            self.parts.append(info)
            if i in model.parent:
                self.loss(name, "parent", "placement baked to world TRS. Parent retained in node map")
            if "NORMAL" in attrs:
                self.loss(name, "NORMAL", "native mesh regenerates normals from geometry")
            for a in sorted(attrs):
                if a in ("POSITION", "NORMAL", "TEXCOORD_0"):
                    continue
                if "skin" in node and a in ("JOINTS_0", "WEIGHTS_0"):
                    continue
                self.loss(name, a, "attribute preserved in snapshot only")
            if "skin" in node:
                local = rig.bind(name, node["skin"], primitive, positions)
                world, key = IDENTITY, None
            else:
                local = [zup(v) for v in positions]
                world = basis(model.world[i])
                key = (
                    attrs["POSITION"],
                    attrs.get("TEXCOORD_0"),
                    attrs.get("NORMAL"),
                    primitive.get("indices"),
                    primitive.get("mode", 4),
                )
            parts = decompose(world)
            if parts is None:
                self.loss(
                    name,
                    "transform",
                    "shear or tiny scales baked into mesh. Shared data made independent",
                )
                local = [transform(world, p) for p in local]
                if dot(world[:3], cross(world[4:7], world[8:11])) < 0:
                    faces = [(a, c, b) for a, b, c in faces]
                key, parts = None, decompose(IDENTITY)
            position, rotation, scale = parts
            info.update(pivot=position, rotation=rotation, scale=scale)
            if key in shared:
                info["linkedTo"] = shared[key]
                self.geometry.append(f"link {shared[key]} {name} :{mat}")
            else:
                try:
                    if size > RECIPE_MAX:
                        raise ValueError("journal exceeds 4 MiB, use smaller sections")
                    uv = model.rows(attrs["TEXCOORD_0"]) if "TEXCOORD_0" in attrs else None
                    fields = triangulated(local, faces, uv, self.shell, name, self.loss)
                except ValueError as exc:
                    if str(exc) not in self.blockers:
                        self.blockers.append(str(exc))
                    continue
                size += len(fields)
                self.geometry.append(f"mesh {name} {fields} :{mat}")
                if key is not None:
                    shared[key] = name
                if "NORMAL" in attrs:
                    normals = model.rows(attrs["NORMAL"])
                    # Preserve smooth silhouettes on meshes carrying non-facet normals.
                    if any(
                        min(dot(face_n, normals[a]), dot(face_n, normals[b]), dot(face_n, normals[c]))
                        < 0.9999
                        for a, b, c in faces
                        for face_n in (
                            unit(
                                cross(sub(positions[b], positions[a]), sub(positions[c], positions[a]))
                            ),
                        )
                    ):
                        self.geometry.append(f"shade {name} 60")
            for op, value, default in (
                ("at", position, (0, 0, 0)),
                ("rotate", rotation, (0, 0, 0)),
                ("scale", scale, (1, 1, 1)),
            ):
                if key in shared and shared[key] != name or value != default:
                    self.geometry.append(f"{op} {name} {xyz(value, ' ')}")

    def result(self):
        model = self.model
        clips = [
            {
                "name": label,
                "loop": loop,
                "seconds": max(t[-1] for _, _, _, t, _ in tracks),
                "channels": len(tracks),
            }
            for label, loop, tracks in model.animations()
        ]
        report = {
            "schema": "joltcad.import.v1",
            "cages": self.cages,
            "finishes": self.finishes,
            "source": model.source,
            "metersZUp": model.extent(),
            "exactWeights": self.exact_weights,
            "pinnedPoints": {name: len(points) for name, points in self.pinned.items()},
            "sourceSha256": digest(model.original) if model.original else None,
            "resources": {name: digest(raw) for name, raw in model.resources.items()},
            "instances": [
                {"host": host, "instance": instance, "node": node}
                for (host, instance), node in model.instances.items()
            ],
            "nodes": [
                {
                    "index": i,
                    "name": model.name(i),
                    "parent": model.parent.get(i),
                    "mesh": model.get("nodes", i).get("mesh"),
                    "localMatrix": list(basis(matrix(model.get("nodes", i)))),
                }
                for i in model.world
            ],
            "snapshotSha256": digest(self.snapshot),
            "triangles": model.triangles,
            "parts": self.parts,
            "materials": len(self.materials),
            "skins": len(model.doc.get("skins", [])),
            "clips": clips,
            "losses": self.losses,
            "blockers": self.blockers,
            "shellMillimeters": self.shell * 1000,
            "images": {n: digest(data) for n, data in self.generated.items()},
            "recipeSha256": digest(self.journal) if self.journal else None,
        }
        if self.journal is not None:
            report["accept"] = digest(encode(report))
        return report

    def save(self, out, accept=None, snapshot_only=False, binary=None):
        if not snapshot_only:
            require(self.journal is not None, "conversion blocked: " + ", ".join(self.blockers[:8]))
            require(
                accept == self.report["accept"],
                "review 'inspect' first, then use the exact --accept hash",
            )
        report = self.report.copy()
        with directory(out) as stage:
            write(stage / "Snapshot.glb", self.snapshot)
            if not snapshot_only:
                exe = engine(binary)
                project, check = build(stage, exe, self.journal, self.generated, "Editable")
                run([exe, "export", project, stage / "Rebuilt.glb"], stage)
                from .gltf import Model

                rebuilt = Model.load(stage / "Rebuilt.glb")
                report["rebuilt"] = {
                    "check": check,
                    "triangles": rebuilt.triangles,
                    "metersZUp": rebuilt.extent(),
                    "clips": len(rebuilt.animations()),
                    "parts": len({p[0] for p in rebuilt.parts}),
                    "primitives": len(rebuilt.parts),
                }
                if self.pinned:
                    from .rig import verify_pins

                    report["rebuilt"]["maxWeightError"] = verify_pins(rebuilt, self.pinned)
            write_json(stage / "Import.json", report)
        return {
            "destination": str(out),
            "losses": len(self.losses),
            "snapshotSha256": digest(self.snapshot),
            "rebuilt": report.get("rebuilt"),
        }
