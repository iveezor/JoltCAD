"""Three-way Blender edit bridge. Keep the recipe, not just its evaluated triangles."""

from __future__ import annotations

from collections import defaultdict
from pathlib import Path
import re

from .common import (
    ID,
    MIB,
    blender,
    build,
    decode,
    digest,
    directory,
    encode,
    engine,
    finite,
    number,
    read,
    recipe,
    relative,
    require,
    run,
    vector,
    write,
    write_json,
    xyz,
)
from .editable import f32, srgb
from .geometry import decompose, distance
from .gltf import Model
from .native import inspect

SCHEMA = "joltcad.bridge.v1"
DIMS = {
    "box": "width depth height bevel segments",
    "cylinder": "radius height sides",
    "cone": "bottom_radius top_radius height sides",
    "sphere": "radius sides rings",
    "torus": "major_radius minor_radius sides tube_sides",
    "text": "width height depth",
    "extrude": "depth",
    "sweep": "radius_x radius_y twist sides",
    "tube": "radius sides",
    "lathe": "sides",
    "leaf": "length width fold arc steps",
}
COUNTS = {"sides", "rings", "steps", "segments", "tube_sides"}


def revision(data, deps):
    return digest(
        encode({"source": digest(data), "assets": {key: digest(v) for key, v in deps.items()}})
    )


class Journal:
    """Keep comments, unrelated commands and whitespace intact during token-level edits."""

    def __init__(self, source):
        self.text = source.decode()
        self.rows, self.definitions, self.spans, self.modified = [], {}, [], {}
        for line in re.finditer(r"[^\n]+", self.text):
            for match in re.finditer(r"[^;]+", line[0].split("//", 1)[0]):
                raw = match[0]
                f = raw.split()
                if not f:
                    continue
                i = len(self.rows)
                offset = line.start() + match.start()
                self.rows.append(f)
                self.spans.append(
                    [(offset + m.start(), offset + m.end()) for m in re.finditer(r"\S+", raw)]
                )
                if len(f) < 2:
                    continue
                if f[0] == "delete":
                    self.definitions.pop(("shape", f[1]), None)
                if f[0] in DIMS or f[0] in ("mesh", "polycage", "reshape"):
                    self.definitions["shape", f[1]] = i
                if f[0] in ("mat", "joint"):
                    self.definitions[f[0], f[1]] = i
        self.additions = []

    def definition(self, kind, name):
        i = self.definitions.get((kind, name))
        return (i, self.rows[i]) if i is not None else (None, [])

    def shape(self, name):
        i, f = self.definition("shape", name)
        if not f:
            return None, [], None, 0
        return (i, f, f[2], 3) if f[0] == "reshape" else (i, f, f[0], 2)

    def parameters(self, name):
        i, f, shape, start = self.shape(name)
        values = {}
        for key, value in zip(DIMS.get(shape, "").split(), f[start:]):
            if value.startswith((":", "@", "^")):
                break
            values[key] = finite(float(value), 1e6)
        return values, shape

    def set(self, row, field, text):
        require(not re.search(r"[;\r\n]", text), "unexpected journal delimiter")
        span = self.spans[row][field]
        require(span not in self.modified or self.modified[span] == text, "inconsistent concurrent edit")
        self.modified[span] = text

    def render(self):
        insert_at = None
        if self.additions and self.rows and self.rows[-1][0] == "require":
            insert_at = self.spans[-1][0][0]
            line_start = self.text.rfind("\n", 0, insert_at) + 1
            if not self.text[line_start:insert_at].strip():
                insert_at = line_start
        result, cursor = [], 0
        inserted = False
        for (start, end), value in sorted(self.modified.items()):
            if insert_at is not None and not inserted and insert_at <= start:
                result.append(self.text[cursor:insert_at])
                prefix = "".join(result)
                sep = "\n" if prefix and not prefix.endswith("\n") else ""
                result.extend((sep, "\n".join(self.additions), "\n"))
                cursor = insert_at
                inserted = True
            result.extend((self.text[cursor:start], value))
            cursor = end
        if self.additions and not inserted:
            if insert_at is not None:
                result.append(self.text[cursor:insert_at])
                prefix = "".join(result)
                sep = "\n" if prefix and not prefix.endswith("\n") else ""
                result.extend((sep, "\n".join(self.additions), "\n", self.text[insert_at:]))
            else:
                result.append(self.text[cursor:])
                prefix = "".join(result)
                sep = "\n" if prefix and not prefix.endswith("\n") else ""
                result.extend((sep, "\n".join(self.additions), "\n"))
        else:
            result.append(self.text[cursor:])
        return "".join(result).encode()


def config(source, textures, model, native):
    journal = Journal(source)
    objects = {}
    slots = defaultdict(dict)
    for i, _, prim, *_ in model.parts:
        name = model.name(i)
        index = prim.get("material")
        material = model.get("materials", index) if index is not None else {}
        slot = prim.get("extras", {}).get("joltSlot") or material.get("extras", {}).get("joltMaterialId")
        slots[name][index] = slot or native[name]["material"]
        params, shape = journal.parameters(name)
        bound = "skin" in model.get("nodes", i)
        objects[name] = {
            "parameters": params,
            "shape": shape,
            "cage": shape in ("mesh", "polycage") and not bound,
            "bound": bound,
            "slotMaterials": list(slots[name].values()),
            **native[name],
        }
    return {"schema": SCHEMA, "revision": revision(source, textures), "objects": objects}


def checkout(source, out, *, binary=None, blender_path="blender", alembic=None):
    data, textures = recipe(source)
    binary = engine(binary)
    with directory(out) as stage:
        original = stage / "Native"
        original.mkdir()
        scene, _ = build(original, binary, data, textures, "Original")
        run([binary, "export", scene, stage / "snapshot.glb", "panels=off"], stage)
        model = Model.load(stage / "snapshot.glb")
        native = inspect(binary, scene, sorted({model.name(i) for i, *_ in model.parts}))
        settings = config(data, textures, model, native)
        if alembic:
            require(alembic in {label for label, _, _ in model.animations()}, "unknown Alembic clip")
            settings["alembic"] = alembic
        write_json(stage / "bridge-input.json", settings)
        blender(blender_path, stage, "checkout")
        state = decode(read(stage / "capture.json", 64 * MIB), 64 * MIB)
        require(
            not state["unknown"] and state["objects"].keys() == settings["objects"].keys(),
            "Blender shortened or changed native names. Use distinct shorter IDs",
        )
        for name, row in state["objects"].items():
            require(
                len(row["slots"]) == len(settings["objects"][name]["slotMaterials"]),
                f"{name}: Blender material slots do not match the native export",
            )
        info = {
            "schema": SCHEMA,
            "revision": settings["revision"],
            "objects": len(native),
            "parameters": sum(len(item["parameters"]) for item in settings["objects"].values()),
            "cages": sum(item["cage"] for item in settings["objects"].values()),
            "bones": len(state["rig"]),
            "snapshot": digest(model.original),
            "baseline": digest(encode(state)),
            "config": digest(encode(settings)),
        }
        if alembic:
            info["alembic"] = decode(read(stage / "Cache.json"))
        write_json(stage / "Bridge.json", info)
    return info


class Merge:
    def __init__(self, settings, before, after, base, current):
        self.a, self.b = before, after
        self.info = settings["objects"]
        self.base, self.current = Journal(base), Journal(current)
        self.changes, self.conflicts = [], []
        self.changed_source = base != current

    def conflict(self, name, detail):
        self.conflicts.append({"name": name, "reason": detail})

    def change(self, name, field, before, after):
        self.changes.append({"name": name, "field": field, "before": before, "after": after})

    def parameters(self, name, before, after):
        row, f, shape, start = self.current.shape(name)
        _, base, old_shape, initial = self.base.shape(name)
        for key, value in before.items():
            wanted = after.get(key)
            if value == wanted:
                continue
            if shape != old_shape or shape not in DIMS or wanted is None:
                self.conflict(name, "shape definition changed or parameter deleted: " + key)
                continue
            j = DIMS[shape].split().index(key)
            if len(f) <= start + j or f[start + j] != base[initial + j]:
                self.conflict(name, f"native and Blender both edited {key}")
                continue
            finite(wanted, 1e6)
            if key in COUNTS and int(wanted) != wanted:
                self.conflict(name, f"{key} must be an integer")
                continue
            self.current.set(row, start + j, str(int(wanted)) if key in COUNTS else number(wanted))
            self.change(name, key, value, wanted)

    def cage(self, name, before, after):
        row, f, shape, start = self.current.shape(name)
        if not before or not after or len(before) != len(after) or shape not in ("mesh", "polycage"):
            self.conflict(name, "direct mesh edit on a procedural or skinned part")
            return
        if self.base.shape(name)[1] != f:
            self.conflict(name, "native cage changed concurrently")
            return
        if shape == "polycage":
            start += 1
        positions = defaultdict(list)
        for j in range(start, f.index("/")):
            p = f32([float(x) for x in f[j].split(",")[:3]])
            positions[p].append(j)
        new_positions = {}
        for p, q in zip(before, after):
            key = tuple(p)
            if key in new_positions and distance(new_positions[key], q) > 1e-6:
                self.conflict(name, "split cage copies diverged across a seam")
                return
            new_positions[key] = q
        changes = 0
        for key, q in new_positions.items():
            if distance(key, q) < 1e-7:
                continue
            if key not in positions:
                self.conflict(name, "evaluated vertex cannot be matched to a native cage point")
                return
            for j in positions[key]:
                self.current.set(row, j, ",".join([xyz(vector(q)), *f[j].split(",")[3:]]))
                changes += 1
        self.change(name, "cage point tokens", 0, changes)

    def placement(self, name, before, after):
        if distance(before, after) < 1e-6:
            return
        result = decompose(vector(after, 16))
        if self.info[name]["bound"] or result is None:
            self.conflict(name, "skinned mesh transform, shear or singular scale")
            return
        if self.changed_source:

            def affecting(journal):
                return [f for f in journal.rows if name in f[1:3] and f[0] not in ("paint", "mat")]

            if affecting(self.current) != affecting(self.base):
                self.conflict(name, "concurrent native placement or geometry edits")
                return
        for key, value in zip(("at", "rotate", "scale"), result):
            self.current.additions.append(f"{key} {name} {xyz(value, ' ')}")
        self.change(name, "world transform", before, after)

    def materials(self):
        owners = defaultdict(set)
        for name, item in self.a["objects"].items():
            for slot, native in zip(item["slots"], self.info[name]["slotMaterials"], strict=True):
                owners[slot].add(native)
        for name, mat in self.a["materials"].items():
            edited = self.b["materials"].get(name)
            if mat == edited:
                continue
            if not mat or not edited or mat["graph"] != edited["graph"]:
                self.conflict(name, "shader graph, image or material identity changed")
                continue
            for native in sorted(owners[name]):
                row, f = self.current.definition("mat", native)
                _, previous = self.base.definition("mat", native)
                if not f or f != previous:
                    self.conflict(native, "material is generated or changed concurrently")
                    continue
                edits = list(f)
                for slot, a in mat["values"].items():
                    b = edited["values"].get(slot)
                    if a == b:
                        continue
                    if b is None or slot == "Base Color" and b[3] != 1:
                        self.conflict(native, "material alpha or socket links changed")
                        continue
                    if slot == "Base Color":
                        edits[2] = srgb(vector(b, 4)[:3])
                    else:
                        target = 3 if slot == "Metallic" else 4
                        while len(edits) <= target:
                            edits.append("0" if len(edits) == 3 else ".48")
                        edits[target] = number(finite(b, 1))
                    self.change(native, slot, a, b)
                for j in range(2, len(f) - 1):
                    if edits[j] != f[j]:
                        self.current.set(row, j, edits[j])
                if edits[len(f) - 1 :] != f[-1:]:
                    self.current.set(row, len(f) - 1, " ".join(edits[len(f) - 1 :]))

    def rig(self):
        if self.a["rig"].keys() != self.b["rig"].keys():
            self.conflict("rig", "joint names or hierarchy changed")
            return
        for name, old in self.a["rig"].items():
            new = self.b["rig"][name]
            if old["parent"] != new["parent"]:
                self.conflict(name, "changed bone parent")
            if distance(old["head"], new["head"]) > 1e-6:
                row, f = self.current.definition("joint", name)
                if not f or f != self.base.definition("joint", name)[1]:
                    self.conflict(name, "missing joint recipe or concurrent joint edit")
                    continue
                for i, value in enumerate(vector(new["head"])):
                    self.current.set(row, i + 3, number(value))
                self.change(name, "joint pivot", old["head"], new["head"])
            elif max(distance(old["tail"], new["tail"]), distance(old["roll"], new["roll"])) > 1e-5:
                self.conflict(name, "bone orientation or tail changed")
        if self.a["motion"] != self.b["motion"]:
            self.conflict("rig", "action curves changed. Preserve them in the edited snapshot")

    def collect(self):
        before, after = self.a["objects"], self.b["objects"]
        for name in self.b["unknown"]:
            self.conflict(name, "new object or duplicate stable ID")
        for name, old in before.items():
            if name not in after:
                self.conflict(name, "missing object or stable ID")
                continue
            new = after[name]
            if old["topology"] != new["topology"]:
                self.conflict(name, "topology changed. Native cage correspondence lost")
                continue
            for key in (
                "revision",
                "name",
                "slots",
                "nativeMaterial",
                "uv",
                "weights",
                "modifiers",
                "parent",
                "colors",
                "shapeKeys",
                "constraints",
                "sharedMesh",
            ):
                if old[key] != new[key]:
                    self.conflict(name, f"{key} changed outside supported native edits")
            if old["shape"] != new["shape"]:
                self.cage(name, old["cage"], new["cage"])
            self.parameters(name, old["parameters"], new["parameters"])
            self.placement(name, old["matrix"], new["matrix"])
        self.materials()
        self.rig()
        if self.a["other"] != self.b["other"]:
            self.conflict("scene", "non-mesh objects added, removed or moved")


def merge(project, edited, out, *, current=None, binary=None, blender_path="blender"):
    project, edited = Path(project), Path(edited)
    require(edited.suffix.lower() == ".blend", "expected an edited .blend file")
    settings = decode(read(project / "bridge-input.json", 16 * MIB))
    info = decode(read(project / "Bridge.json", MIB))
    before = decode(read(project / "capture.json", 64 * MIB), 64 * MIB)
    require(
        info["schema"] == settings["schema"] == SCHEMA
        and info["config"] == digest(encode(settings))
        and info["baseline"] == digest(encode(before)),
        "bridge metadata changed",
    )
    require(all(ID.fullmatch(key) for key in settings["objects"]), "invalid bridge object ID")
    base, textures = recipe(relative(project, "Native/Original.jolt"))
    require(info["revision"] == settings["revision"] == revision(base, textures), "base recipe changed")
    snapshot = read(project / "snapshot.glb")
    require(info["snapshot"] == digest(snapshot), "snapshot changed")
    data, assets = recipe(current) if current else (base, textures)
    binary = engine(binary)
    with directory(out) as stage:
        write(stage / "Edited.blend", read(edited))
        write(stage / "Original.glb", snapshot)
        write(stage / "Current.jolt", data)
        for name, raw in assets.items():
            write(stage / name, raw)
        write_json(stage / "bridge-input.json", settings)
        blender(blender_path, stage, "capture")
        after = decode(read(stage / "capture.json", 64 * MIB), 64 * MIB)
        diff = Merge(settings, before, after, base, data)
        try:
            diff.collect()
            if not diff.conflicts:
                candidate = diff.current.render()
                with directory(stage / "Merged") as result:
                    scene, _ = build(result, binary, candidate, assets, "Edited")
                    run([binary, "export", scene, result / "Edited.glb", "panels=off"], result)
                    Model.load(result / "Edited.glb")
        except (ValueError, KeyError, TypeError, IndexError) as exc:
            diff.conflict("recipe", str(exc))
        report = {
            "schema": "joltcad.diff.v1",
            "base": info["revision"],
            "current": revision(data, assets),
            "changes": diff.changes,
            "conflicts": diff.conflicts,
            "merged": None if diff.conflicts else revision(candidate, assets),
            "pass": not diff.conflicts,
        }
        write_json(stage / "Diff.json", report)
    return report
