"""Fixed background Blender adapter. Run only from the interchange CLI in an isolated stage."""

from __future__ import annotations

import hashlib
import json
from pathlib import Path
import struct
import sys

import bpy

sys.path.insert(0, str(Path(__file__).resolve().parent))
from measure import MeshStats


def check(condition, detail):
    if not condition:
        raise ValueError(detail)


def save_json(filename, value):
    with Path(filename).open("x", encoding="utf8") as out:
        json.dump(value, out, sort_keys=True, allow_nan=False, separators=(",", ":"))


def load():
    result = bpy.ops.import_scene.gltf(
        filepath=str(Path("snapshot.glb").resolve()),
        merge_vertices=False,
        import_pack_images=True,
        disable_bone_shape=True,
    )
    check(result == {"FINISHED"}, "Blender glTF import failed")
    bpy.context.scene.unit_settings.system = "METRIC"
    bpy.context.view_layer.update()


def measure():
    scene = bpy.context.scene
    meshes = {}
    shader_values = {}
    for obj in scene.objects:
        if obj.type != "MESH":
            continue
        me = obj.data
        me.calc_loop_triangles()
        uv_layer = me.uv_layers.active
        armature = obj.find_armature()
        bones = [b.name for b in armature.data.bones] if armature else []
        groups = {v.index: v.name for v in obj.vertex_groups}
        stats = MeshStats()
        slots = set()
        for tri in me.loop_triangles:
            slot = tri.material_index
            if slot not in slots:
                mat = obj.material_slots[slot].material if slot < len(obj.material_slots) else None
                if mat not in shader_values:
                    factors = None
                    nodes = mat.node_tree.nodes if mat and mat.node_tree else []
                    shader = next((n for n in nodes if n.type == "BSDF_PRINCIPLED"), None)
                    if shader:
                        sockets = [
                            shader.inputs[k] for k in ("Base Color", "Alpha", "Metallic", "Roughness")
                        ]
                        if not any(s.is_linked for s in sockets):
                            factors = [
                                *sockets[0].default_value[:3],
                                *(s.default_value for s in sockets[1:]),
                            ]
                    shader_values[mat] = factors
                factors = shader_values[mat]
                stats.slot(slot, 0, mat.name if mat else "", factors)
                slots.add(slot)
            stats.slot(slot, 1)
            for i in tri.loops:
                v = me.vertices[me.loops[i].vertex_index]
                uv = uv_layer.data[i].uv if uv_layer else None
                weights = {groups[g.group]: g.weight for g in v.groups} if armature else {}
                stats.add(
                    obj.matrix_world @ v.co,
                    (uv.x, 1 - uv.y) if uv is not None else None,
                    me.corner_normals[i].vector,
                    weights,
                )
        meshes[obj.name] = stats.result(obj.name, len(slots), bones)
    check(meshes, "Blender did not import any meshes")
    fps = scene.render.fps / scene.render.fps_base
    clips = [
        {"name": a.name, "start": a.frame_range[0] / fps, "end": a.frame_range[1] / fps}
        for a in bpy.data.actions
    ]
    save_json(
        "blender.json",
        {
            "version": bpy.app.version_string,
            "parts": list(meshes.values()),
            "clips": clips,
            "packedImages": sum(bool(i.packed_file) for i in bpy.data.images),
        },
    )


def hash_rows(rows, fmt):
    h = hashlib.sha256()
    row = struct.Struct(fmt)
    for values in rows:
        h.update(row.pack(*values))
    return h.hexdigest()


def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, allow_nan=False).encode()).hexdigest()


def material_info(mat):
    if mat is None or mat.node_tree is None:
        return None
    nodes = mat.node_tree.nodes
    shader = next((x for x in nodes if x.type == "BSDF_PRINCIPLED"), None)
    values = {}
    if shader:
        for slot in ("Base Color", "Metallic", "Roughness"):
            socket = shader.inputs[slot]
            if not socket.is_linked:
                v = socket.default_value
                values[slot] = list(v) if slot == "Base Color" else float(v)
    fingerprint = []
    for node in nodes:
        inputs = []
        for socket in node.inputs:
            if node == shader and socket.name in values:
                continue
            value = getattr(socket, "default_value", None)
            if hasattr(value, "__iter__") and not isinstance(value, str):
                value = list(value)
            elif not isinstance(value, (str, float, int, type(None))):
                value = getattr(value, "name", None)
            inputs.append((socket.identifier, value))
        image = getattr(node, "image", None)
        texture = None
        if image:
            texture = (
                image.name,
                image.filepath,
                image.is_dirty,
                image.colorspace_settings.name,
                hashlib.sha256(image.packed_file.data).hexdigest() if image.packed_file else None,
            )
        fingerprint.append((node.name, node.type, inputs, texture))
    links = [
        (link.from_node.name, link.from_socket.identifier, link.to_node.name, link.to_socket.identifier)
        for link in mat.node_tree.links
    ]
    return {"name": mat.name, "values": values, "graph": digest([fingerprint, links])}


def animation_digest():
    actions = []
    for action in bpy.data.actions:
        curves = []
        if hasattr(action, "layers"):
            bags = [
                bag
                for layer in action.layers
                for strip in layer.strips
                for bag in getattr(strip, "channelbags", [])
            ]
            sources = [bag.fcurves for bag in bags]
        else:
            sources = [action.fcurves]
        for source in sources:
            for curve in source:
                curves.append(
                    (
                        curve.data_path,
                        curve.array_index,
                        [
                            (list(pt.co), pt.interpolation, list(pt.handle_left), list(pt.handle_right))
                            for pt in curve.keyframe_points
                        ],
                    )
                )
        actions.append([action.name, curves])
    return digest(actions)


def capture(config, initialize):
    scene = bpy.context.scene
    saved, rig, unknown = {}, {}, []
    materials = {}
    other = {}
    count = 0
    for obj in scene.objects:
        if obj.type == "ARMATURE":
            for bone in obj.data.bones:
                check(bone.name not in rig, "duplicate bone name")
                rig[bone.name] = {
                    "parent": bone.parent.name if bone.parent else None,
                    "head": list(obj.matrix_world @ bone.head_local),
                    "tail": list(obj.matrix_world @ bone.tail_local),
                    "roll": list(bone.z_axis),
                }
            continue
        if obj.type != "MESH":
            other[obj.name] = [obj.type, [x for row in obj.matrix_world for x in row]]
            continue
        key = obj.name if initialize else obj.get("jolt_id")
        if not isinstance(key, str) or key not in config["objects"] or key in saved:
            unknown.append(obj.name)
            continue
        info = config["objects"][key]
        me = obj.data
        count += len(me.loops)
        check(count <= 3_000_000, "bridge exceeds corner limit")
        if initialize:
            obj["jolt_id"] = key
            obj["jolt_revision"] = config["revision"]
            obj["jolt_material"] = info["material"]
            for label, v in info["parameters"].items():
                obj["jolt_" + label] = float(v)
        slots = []
        for slot in obj.material_slots:
            mat = slot.material
            slots.append(mat.name if mat else None)
            if mat and mat.name not in materials:
                materials[mat.name] = material_info(mat)
        point_hash = hash_rows((v.co for v in me.vertices), "<3f")
        indices = hash_rows(((v.vertex_index,) for v in me.loops), "<I")
        edges = hash_rows((edge.vertices for edge in me.edges), "<II")
        sizes = hash_rows(((face.loop_total, face.material_index) for face in me.polygons), "<II")
        uv = [hash_rows((v.uv for v in layer.data), "<2f") for layer in me.uv_layers]
        groups = digest(
            [
                [v.name for v in obj.vertex_groups],
                [[(g.group, g.weight) for g in v.groups] for v in me.vertices],
            ]
        )
        colors = {a.name: hash_rows((v.color for v in a.data), "<4f") for a in me.color_attributes}
        keys = [] if not me.shape_keys else [k.name for k in me.shape_keys.key_blocks]
        modifiers = [
            (
                m.name,
                m.type,
                m.show_viewport,
                m.show_render,
                getattr(m, "vertex_group", ""),
                getattr(m, "use_deform_preserve_volume", None),
                getattr(getattr(m, "object", None), "name", None),
            )
            for m in obj.modifiers
        ]
        cage = [list(v.co) for v in me.vertices] if info["cage"] else None
        saved[key] = {
            "name": obj.name,
            "slots": slots,
            "sharedMesh": me.name,
            "revision": obj.get("jolt_revision"),
            "nativeMaterial": obj.get("jolt_material"),
            "matrix": [x for row in obj.matrix_world for x in row],
            "parameters": {k: obj.get("jolt_" + k) for k in info["parameters"]},
            "topology": digest([len(me.vertices), edges, indices, sizes]),
            "shape": point_hash,
            "uv": uv,
            "cage": cage,
            "weights": groups,
            "colors": colors,
            "shapeKeys": keys,
            "modifiers": modifiers,
            "constraints": [(c.name, c.type) for c in obj.constraints],
            "parent": obj.parent.name if obj.parent else None,
        }
    save_json(
        "capture.json",
        {
            "objects": saved,
            "rig": rig,
            "unknown": sorted(unknown),
            "materials": materials,
            "motion": animation_digest(),
            "other": other,
        },
    )


def rehearse():
    """Load a single render variant and its separate proxies in an empty local scene."""
    from mathutils import Vector

    load()
    doc = json.loads(Path("game-input.json").read_text(encoding="utf8"))
    scene = bpy.context.scene
    parts = [o for o in scene.objects if o.type == "MESH"]
    mapping = {p["node"]: p["source"] for p in doc["parts"]}
    check(set(mapping) == {o.name for o in parts}, "Blender render component mismatch")
    for obj in parts:
        check(obj.active_material, f"{obj.name}: material missing")
        source = doc["native"][mapping[obj.name]]
        if not obj.find_armature():
            check(
                (obj.matrix_world.translation - Vector(source["pivot"])).length <= 0.0001,
                f"{obj.name}: Blender pivot drift",
            )
    result = bpy.ops.import_scene.gltf(
        filepath=str(Path("Colliders.glb").resolve()), merge_vertices=False, disable_bone_shape=True
    )
    check(result == {"FINISHED"}, "invalid proxy GLB")
    bpy.context.view_layer.update()
    for item in [*doc["proxies"], *doc["markers"]]:
        obj = scene.objects.get(item["name"])
        p = item["center"] if "center" in item else item["position"]
        check(
            obj and (obj.matrix_world.translation - Vector(p)).length <= 0.0001,
            "attachment or collision marker not at expected position",
        )
        obj.hide_render = True
        obj.display_type = "WIRE"
    for fx in doc["effects"]:
        lamp = bpy.data.lights.new(fx["name"], "POINT") if fx["kind"] == "light" else None
        if lamp:
            lamp.color = [c / 255 for c in fx["color"]]
            lamp.energy = fx["brightness"]
            lamp.use_custom_distance = True
            lamp.cutoff_distance = fx["range"]
        obj = bpy.data.objects.new("FX." + fx["name"], lamp)
        scene.collection.objects.link(obj)
        obj.location = fx["position"]
        obj["native_kind"] = fx["kind"]
    save_json(
        "Rehearsal.json",
        {
            "version": bpy.app.version_string,
            "components": len(parts),
            "armatures": sum(o.type == "ARMATURE" for o in scene.objects),
            "effects": len(doc["effects"]),
            "colliders": len(doc["proxies"]),
            "markers": len(doc["markers"]),
        },
    )
    result = bpy.ops.wm.save_as_mainfile(
        filepath=str(Path("Rehearsal.blend").resolve()),
        copy=True,
        relative_remap=False,
        check_existing=False,
    )
    check(result == {"FINISHED"}, "failed to save rehearsal")


def alembic(clip):
    """An optional evaluated point cache for consumers without skeletal animation."""
    import math

    scene = bpy.context.scene
    action = bpy.data.actions.get(clip)
    rigs = [o for o in scene.objects if o.type == "ARMATURE"]
    check(action and len(rigs) == 1, "Alembic requires one armature and one named action")
    anim = rigs[0].animation_data
    anim.use_nla = False
    anim.action = action
    if hasattr(anim, "action_slot"):
        anim.action_slot = action.slots[0]
    start, end = math.floor(action.frame_range[0]), math.ceil(action.frame_range[1])
    check(0 < end - start <= 600, "Alembic requires 1..600 frames")
    meshes = [o for o in scene.objects if o.type == "MESH"]
    check(
        sum(len(o.data.vertices) for o in meshes) * (end - start + 1) <= 5_000_000,
        "Alembic exceeds 5 million animated vertices",
    )
    frames = sorted({start, (start + end) // 2, end})

    def probe():
        current = bpy.context.scene
        summary = []
        for frame in frames:
            current.frame_set(frame)
            graph = bpy.context.evaluated_depsgraph_get()
            coords = []
            for obj in current.objects:
                if obj.type == "MESH":
                    evaluated = obj.evaluated_get(graph)
                    coords.extend(evaluated.matrix_world @ v.co for v in evaluated.data.vertices)
            summary.append([f(p[k] for p in coords) for f in (min, max) for k in range(3)])
        return summary

    expected = probe()
    bpy.ops.object.select_all(action="DESELECT")
    for obj in meshes:
        obj.select_set(True)
    file = str(Path("Motion.abc").resolve())
    status = bpy.ops.wm.alembic_export(
        filepath=file,
        start=start,
        end=end,
        selected=True,
        flatten=True,
        uvs=True,
        normals=True,
        export_custom_properties=False,
        as_background_job=False,
        init_scene_frame_range=False,
    )
    check(status == {"FINISHED"}, "Alembic cache export failed")
    bpy.ops.wm.read_factory_settings(use_empty=True)
    status = bpy.ops.wm.alembic_import(filepath=file, as_background_job=False, validate_meshes=True)
    check(status == {"FINISHED"}, "Alembic cache reimport failed")
    actual = probe()
    error = max(abs(x - y) for a, b in zip(actual, expected) for x, y in zip(a, b))
    check(error < 0.0001, f"Alembic bounds differ by {error} m")
    save_json(
        "Cache.json",
        {
            "clip": clip,
            "startFrame": start,
            "endFrame": end,
            "sampledFrames": frames,
            "maximumBoundsErrorMeters": error,
            "losses": [
                "evaluated point cache only",
                "no native recipe, material graph, joints or constraints",
            ],
        },
    )


def main():
    check(bpy.app.background and not bpy.data.filepath, "use a fresh background process")
    bpy.ops.wm.read_factory_settings(use_empty=True)
    job, *options = sys.argv[sys.argv.index("--") + 1 :]
    if job == "rehearse":
        rehearse()
        return
    if job == "measure":
        load()
        measure()
        if "export" in options:
            result = bpy.ops.export_scene.gltf(
                filepath=str(Path("Blender.glb").resolve()),
                export_format="GLB",
                export_yup=True,
                export_animations=True,
                export_skins=True,
                export_extras=True,
                export_armature_object_remove=True,
                export_force_sampling=False,
            )
            check(result == {"FINISHED"}, "Blender re-export failed")
        return
    check(job in ("checkout", "capture"), "unknown Blender job")
    config = json.loads(Path("bridge-input.json").read_text(encoding="utf8"))
    if job == "checkout":
        load()
        capture(config, True)
        check(not Path("Project.blend").exists(), "existing project")
        result = bpy.ops.wm.save_as_mainfile(
            filepath=str(Path("Project.blend").resolve()),
            copy=True,
            relative_remap=False,
            check_existing=False,
        )
        check(result == {"FINISHED"}, "failed to save blend file")
        if config.get("alembic"):
            alembic(config["alembic"])
    else:
        result = bpy.ops.wm.open_mainfile(
            filepath=str(Path("Edited.blend").resolve()), use_scripts=False, load_ui=False
        )
        check(result == {"FINISHED"}, "failed to open blend file")
        capture(config, False)


if __name__ == "__main__":
    main()
