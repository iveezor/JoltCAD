"""Trusted Blender adapter. Run only from evaluation.py on its own fresh artifacts."""
import json
import math
import sys
import tempfile
from pathlib import Path
from time import perf_counter_ns

import bmesh
import bpy
from mathutils import Matrix, Quaternion, Vector


def require(test, message):
    if not test:
        raise ValueError(message)


def fresh(path):
    require(not path.exists() and not path.is_symlink(), f"Occupied output: {path.name}")
    return str(path)


def material(name, rgb, metal, rough):
    m = bpy.data.materials.new(name=name)
    if bpy.app.version < (5, 0, 0) and not m.use_nodes:
        m.use_nodes = True
    def linear(c):
        c /= 255
        return c/12.92 if c <= .04045 else ((c+.055)/1.055)**2.4
    rgba = tuple(map(linear, bytes.fromhex(rgb)))+(1,)
    inputs = m.node_tree.nodes["Principled BSDF"].inputs
    inputs["Base Color"].default_value = rgba
    inputs["Metallic"].default_value = metal
    inputs["Roughness"].default_value = rough
    m.diffuse_color = rgba
    return m


def profile(shape, args):
    """Build capped rings independently in bpy, from the common profile dimensions."""
    if shape == "extrude":
        height, *xy = args
        area = sum(x*v-y*u for (x, y), (u, v) in zip(xy, xy[1:]+xy[:1]))
        if area < 0:
            xy.reverse()
        rings = [[(x, y, z) for x, y in xy] for z in (-height/2, height/2)]
    elif shape == "lathe":
        count, *sections = args
        angles = [i*math.tau/count for i in range(count)]
        rings = [[(r*math.cos(a), r*math.sin(a), z) for a in angles] for r, z in sections]
    elif shape == "taper":
        rings = []
        for z, w, d, *offset in args:
            x, y = offset or (0, 0)
            rings.append([(x+u*w/2, y+v*d/2, z) for u, v in ((-1,-1), (1,-1), (1,1), (-1,1))])
    else:
        raise ValueError("unknown shape")
    count = len(rings[0])
    vertices = [v for ring in rings for v in ring]
    faces = []
    for level in range(len(rings)-1):
        for i in range(count):
            a, b = level*count+i, level*count+(i+1)%count
            faces.append((a, b, b+count, a+count))
    faces.extend((tuple(reversed(range(count))), tuple(range(len(vertices)-count, len(vertices)))))
    mesh = bpy.data.meshes.new("profile")
    mesh.from_pydata(vertices, [], faces)
    mesh.update()
    if shape == "lathe":
        for face in list(mesh.polygons)[:-2]:
            face.use_smooth = True
    obj = bpy.data.objects.new("profile", mesh)
    bpy.context.collection.objects.link(obj)
    return obj


def project_uv(mesh):
    # Planar projection per face. These are starter UVs with overlaps, never a baked atlas.
    uv = mesh.uv_layers.new(name="Surface")
    size = 2*max(abs(c) for v in mesh.vertices for c in v.co)
    for face in mesh.polygons:
        dominant = max(range(3), key=lambda i: abs(face.normal[i]))
        a, b = (dominant+1)%3, (dominant+2)%3
        if face.normal[dominant] < 0:
            a, b = b, a
        for i in face.loop_indices:
            v = mesh.vertices[mesh.loops[i].vertex_index].co
            uv.data[i].uv = (.5+v[a]/size, .5+v[b]/size)


def sphere(radius, sides, rings):
    # Blender's UV-sphere operator can permute face order across fresh processes.
    # Use ordered latitude rings in the editable mesh, including split seam UVs.
    vertices = [(0, 0, -radius)]
    for i in range(1, rings):
        angle = math.pi*(i/rings-.5)
        r, z = radius*math.cos(angle), radius*math.sin(angle)
        vertices.extend((r*math.cos(math.tau*j/sides), r*math.sin(math.tau*j/sides), z)
                        for j in range(sides))
    vertices.append((0, 0, radius))
    faces, coords = [], []
    for i in range(rings):
        v, v1 = i/rings, (i+1)/rings
        for j in range(sides):
            u, u1 = j/sides, (j+1)/sides
            a, b = (i-1)*sides+j+1, (i-1)*sides+(j+1)%sides+1
            if i == 0:
                faces.append((0, b+sides, a+sides))
                coords.extend((((u+u1)/2, v), (u1, v1), (u, v1)))
            elif i == rings-1:
                faces.append((a, b, len(vertices)-1))
                coords.extend(((u, v), (u1, v), ((u+u1)/2, v1)))
            else:
                faces.append((a, b, b+sides, a+sides))
                coords.extend(((u, v), (u1, v), (u1, v1), (u, v1)))
    mesh = bpy.data.meshes.new("Sphere")
    mesh.from_pydata(vertices, [], faces)
    mesh.update()
    uv = mesh.uv_layers.new(name="Surface")
    for loop, xy in zip(uv.data, coords, strict=True):
        loop.uv = xy
    obj = bpy.data.objects.new("Sphere", mesh)
    bpy.context.collection.objects.link(obj)
    return obj


def build_part(name, p, slots):
    shape, args = p["shape"], p["args"]
    if shape == "box":
        bpy.ops.mesh.primitive_cube_add(size=1, calc_uvs=False)
        obj = bpy.context.object
        obj.data.transform(Matrix.Diagonal((*args[:3], 1)))
        if args[3]:
            bm = bmesh.new()
            bm.from_mesh(obj.data)
            bmesh.ops.bevel(bm, geom=list(bm.edges), offset=args[3], segments=args[4],
                            affect="EDGES", clamp_overlap=True, profile=.5)
            for face in bm.faces:
                face.smooth = True
            bm.to_mesh(obj.data)
            bm.free()
            obj.data.update()
    elif shape == "cylinder":
        bpy.ops.mesh.primitive_cylinder_add(vertices=args[2], radius=args[0], depth=args[1])
        obj = bpy.context.object
        for poly in obj.data.polygons:
            poly.use_smooth = len(poly.vertices) == 4
    elif shape == "sphere":
        obj = sphere(*args)
    elif shape == "torus":
        bpy.ops.mesh.primitive_torus_add(major_radius=args[0], minor_radius=args[1],
                                        major_segments=args[2], minor_segments=args[3])
        obj = bpy.context.object
    else:
        obj = profile(shape, args)
    if shape in ("sphere", "torus"):
        for face in obj.data.polygons:
            face.use_smooth = True
    if not obj.data.uv_layers:
        project_uv(obj.data)
    obj.name = obj.data.name = name
    obj.location = p["at"]
    obj.scale = p["scale"]
    obj.rotation_euler = tuple(map(math.radians, p["rotation"]))
    obj.data.materials.append(slots[p["slot"]])
    require(obj.name == name, "duplicate object name")
    return obj


def bind(sheet, objects):
    rig = sheet["rig"]
    data = bpy.data.armatures.new("Skeleton")
    arm = bpy.data.objects.new("Skeleton", data)
    bpy.context.collection.objects.link(arm)
    bpy.context.view_layer.objects.active = arm
    arm.select_set(True)
    bpy.ops.object.mode_set(mode="EDIT")
    for name in ("root", "body", "port", "starboard"):
        bone = data.edit_bones.new(name)
        bone.head = rig["joints"][name]
        bone.tail = bone.head+Vector((0, .085, 0))
        if name != "root":
            bone.parent = data.edit_bones["root" if name == "body" else "body"]
    bpy.ops.object.mode_set(mode="OBJECT")
    for name, obj in objects.items():
        obj.parent = arm
        group = obj.vertex_groups.new(name=sheet["parts"][name]["bone"])
        group.add(list(range(len(obj.data.vertices))), 1, "REPLACE")
        obj.modifiers.new("Skin", "ARMATURE").object = arm
    for name, sign in (("port", 1), ("starboard", -1)):
        pose = arm.pose.bones[name]
        pose.rotation_mode = "QUATERNION"
        for i, angle in enumerate(rig["angles"]):
            pose.rotation_quaternion = Quaternion((0, 1, 0), math.radians(angle*sign))
            pose.keyframe_insert(data_path="rotation_quaternion", frame=i*rig["fps"]//4)
    action = arm.animation_data.action
    action.name = "beat"
    if hasattr(action, "layers"):
        curves = [f for layer in action.layers for strip in layer.strips
                  for bag in strip.channelbags for f in bag.fcurves]
    else:
        curves = action.fcurves
    for curve in curves:
        for key in curve.keyframe_points:
            key.interpolation = "LINEAR"
    scene = bpy.context.scene
    scene.render.fps = rig["fps"]
    scene.frame_start, scene.frame_end = 0, rig["fps"]
    scene.frame_set(0)


def author(sheet):
    slots = {k: material(k, *v) for k, v in sheet["swatches"].items()}
    objects = {k: build_part(k, p, slots) for k, p in sheet["parts"].items()}
    if sheet["rig"]:
        bind(sheet, objects)
    bpy.context.view_layer.update()


def edit(sheet):
    for name, operations in sheet["edit"].items():
        obj = bpy.context.scene.objects[name]
        if "scale" in operations:
            obj.scale = operations["scale"]
        if "at" in operations:
            obj.location = operations["at"]
    bpy.context.view_layer.update()


def save(path):
    bpy.context.preferences.filepaths.save_version = 0
    result = bpy.ops.wm.save_as_mainfile(filepath=fresh(path), copy=True, compress=False)
    require(result == {"FINISHED"}, "native save failed")


def export(path, sheet):
    result = bpy.ops.export_scene.gltf(filepath=fresh(path), export_format="GLB",
                                       export_animations=bool(sheet["rig"]), export_yup=True,
                                       export_frame_range=True, export_force_sampling=True,
                                       export_skins=True, export_texcoords=True, export_normals=True)
    require(result == {"FINISHED"}, "native GLB export failed")


def opened(path):
    require(path.is_file() and not path.is_symlink(), "expected a local generated artifact")
    if path.suffix == ".blend":
        result = bpy.ops.wm.open_mainfile(filepath=str(path), use_scripts=False, load_ui=False)
    else:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        bpy.context.scene.render.fps = 24
        result = bpy.ops.import_scene.gltf(filepath=str(path), merge_vertices=False, disable_bone_shape=True)
    require(result == {"FINISHED"}, "reopen failed")
    bpy.context.scene.frame_set(0)


def audit_import(sheet):
    scene = bpy.context.scene
    objects = {o.name: o for o in scene.objects if o.type == "MESH"}
    require(set(objects) == set(sheet["parts"]), f"import changed named parts {set(objects)^set(sheet['parts'])}")
    require(all(o.active_material and o.data.uv_layers.active for o in objects.values()),
            "import lost UVs or materials")
    report = dict(meshes=len(objects), triangles=sum(len(p.vertices)-2 for o in objects.values()
                                                     for p in o.data.polygons))
    if not sheet["rig"]:
        require(not any(o.type == "ARMATURE" for o in scene.objects), "unexpected rig")
        return report
    arm, = [o for o in scene.objects if o.type == "ARMATURE"]
    require(set(arm.data.bones.keys()) == set(sheet["rig"]["joints"]), "missing joints")
    require(all(o.find_armature() == arm for o in objects.values()), "detached skin")
    action, = list(bpy.data.actions)
    anim = arm.animation_data
    anim.use_nla = False
    anim.action = action
    if hasattr(anim, "action_slot"):
        anim.action_slot = action.slots[0]
    first, maximum, seam, excursion = {}, 0., 0., 0.
    for i, angle in enumerate(sheet["rig"]["angles"]):
        scene.frame_set(i*scene.render.fps//4)
        graph = bpy.context.evaluated_depsgraph_get()
        for name, obj in objects.items():
            posed = obj.evaluated_get(graph)
            vertices = [posed.matrix_world @ v.co for v in posed.data.vertices]
            if i == 0:
                first[name] = vertices
                continue
            bone = sheet["parts"][name]["bone"]
            pivot = Vector(sheet["rig"]["joints"][bone])
            rotation = Quaternion((0, 1, 0), math.radians(angle*{"port": 1, "starboard": -1}.get(bone, 0)))
            require(len(vertices) == len(first[name]), "pose changed vertex count")
            for v, rest in zip(vertices, first[name]):
                maximum = max(maximum, (v - (rotation @ (rest-pivot) + pivot)).length)
                excursion = max(excursion, (v-rest).length)
                if i == 4:
                    seam = max(seam, (v-rest).length)
    scene.frame_set(0)
    require(maximum < .0001 and seam < .0001 and excursion > .15,
            f"motion, pose error={maximum:.7f}, loop seam={seam:.7f}, excursion={excursion:.7f} m")
    report.update(poses=5, max_pose_error_m=maximum, loop_seam_m=seam, excursion_m=excursion)
    return report


def light(name, pos, target, power, diameter=None):
    data = bpy.data.lights.new(name, "AREA" if diameter else "POINT")
    obj = bpy.data.objects.new(name, data)
    bpy.context.collection.objects.link(obj)
    obj.location = pos
    data.energy = power
    if diameter:
        data.shape, data.size = "DISK", diameter
        obj.rotation_euler = (target-pos).to_track_quat("-Z", "Y").to_euler()
    return obj


def stage(sheet, helper=False):
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = 16
    scene.cycles.use_adaptive_sampling = False
    scene.cycles.use_denoising = True
    scene.cycles.denoiser = "OPENIMAGEDENOISE"
    if hasattr(scene.cycles, "denoising_use_gpu"):
        scene.cycles.denoising_use_gpu = False
    scene.cycles.seed = 509
    scene.render.resolution_x, scene.render.resolution_y = sheet["size"]
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = "PNG"
    scene.render.image_settings.color_mode = "RGB"
    scene.render.image_settings.color_depth = "8"
    scene.render.use_stamp = False
    scene.view_settings.view_transform = "AgX"
    scene.world = bpy.data.worlds.new("Backdrop")
    if bpy.app.version < (5, 0, 0):
        scene.world.use_nodes = True
    sky = scene.world.node_tree.nodes.get("Background")
    sky.inputs["Color"].default_value = (.105, .125, .15, 1)
    sky.inputs["Strength"].default_value = .84
    scene.camera = bpy.data.objects.new("Lens", bpy.data.cameras.new("Lens"))
    bpy.context.collection.objects.link(scene.camera)
    target = Vector(sheet["center"])
    span = sheet["span"]
    key = light("Softbox", target+Vector((.8, -1.4, 1.65))*span, target, 64*span**2, 1.1*span)
    light("Fill", target+Vector((-1.2, -.41, .4))*span, target, 27*span**2, 1.1*span)
    light("Edge", target+Vector((.1, 1.1, 1.43))*span, target, 72*span**2, .86*span)
    if helper:
        # The only external finish intervention. Never save this over either authored asset.
        for name, part in sheet["parts"].items():
            if part["slot"] == "signal":
                inputs = next(n for n in scene.objects[name].active_material.node_tree.nodes
                              if n.type == "BSDF_PRINCIPLED").inputs
                inputs["Emission Color"].default_value = (1., .118, .031, 1)
                inputs["Emission Strength"].default_value = 1.4
        lamp = light("Accent", Vector(sheet["focus"])+Vector((.08, -.13, .065))*span,
                     target, .87*span**2)
        lamp.data.color = (1., .28, .08)
        lamp.data.shadow_soft_size = .064*span
    return key


def still(sheet, output, camera="hero"):
    scene = bpy.context.scene
    c = sheet["cameras"][camera]
    cam = scene.camera
    cam.location = c["eye"]
    cam.rotation_euler = (Vector(c["target"])-cam.location).to_track_quat("-Z", "Y").to_euler()
    cam.data.lens, cam.data.sensor_width = c["lens"], c["sensor"]
    cam.data.sensor_fit = "HORIZONTAL"
    scene.render.filepath = fresh(output)
    require(bpy.ops.render.render(write_still=True) == {"FINISHED"}, "render failed")


def plates(sheet, folder, route):
    scene = bpy.context.scene
    key = stage(sheet, route == "helper")
    still(sheet, folder/"profile.png", "profile")
    if sheet["rig"]:
        for i in range(12):
            scene.frame_set(2*i)
            still(sheet, folder/f"motion-{i:02}.png")
        scene.frame_set(0)
    target = Vector(sheet["focus"])
    key.location = target+Vector((1.26, -.12, .14))*sheet["span"]
    key.rotation_euler = (target-key.location).to_track_quat("-Z", "Y").to_euler()
    key.data.size = .23*sheet["span"]
    still(sheet, folder/"grazing.png", "detail")
    # Start over from the original GLB so clay can never inherit an accent light.
    opened(folder/"original.glb")
    stage(sheet)
    clay = material("Clay", "C6C3BC", 0., .64)
    bpy.context.view_layer.material_override = clay
    still(sheet, folder/"clay.png")


def resident(sheet, folder, repeats):
    require(1 <= repeats <= 100, "unbounded resident block")
    expected = (folder/"revised.glb").read_bytes()
    def verify(path):
        raw = path.read_bytes()
        if raw != expected:
            with (folder/("mismatch-"+path.name)).open("xb") as mismatch:
                mismatch.write(raw)
            raise ValueError(f"resident {path.name} differs from approved revised GLB")
    times = []
    for i in range(2+repeats):
        with tempfile.TemporaryDirectory(dir=folder) as tmp:
            path = Path(tmp)
            start = perf_counter_ns()
            opened(folder/"original.blend")
            opened_ns = perf_counter_ns() - start
            start = perf_counter_ns()
            edit(sheet)
            save(path/"edit.blend")
            commit_ns = perf_counter_ns() - start
            start = perf_counter_ns()
            export(path/"edit.glb", sheet)
            export_ns = perf_counter_ns() - start
            verify(path/"edit.glb")
            opened(path/"edit.blend")
            export(path/"reopened.glb", sheet)
            verify(path/"reopened.glb")
            if i >= 2:
                times.append(dict(reopen_ns=opened_ns, commit_ns=commit_ns, export_ns=export_ns,
                                  allocations=None, allocated_bytes=None))
    with (folder/"resident.json").open("x", encoding="utf-8") as out:
        json.dump(times, out)


def main():
    require(bpy.app.background and not bpy.data.filepath, "Use an empty background process")
    mode, sheet_path, case, route = sys.argv[sys.argv.index("--")+1:]
    sheet = json.loads(Path(sheet_path).read_text(encoding="utf-8"))
    folder = Path(case)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    if mode == "create":
        author(sheet)
        save(folder/"original.blend")
        export(folder/"original.glb", sheet)
    elif mode == "edit":
        opened(folder/"original.blend")
        edit(sheet)
        save(folder/"revised.blend")
        export(folder/"revised.glb", sheet)
    elif mode == "resident":
        resident(sheet, folder, int(route))
    elif mode == "reopen":
        opened(folder/"original.blend")
        require(len(sheet["parts"]) == sum(o.type == "MESH" for o in bpy.context.scene.objects),
                "reopen lost objects")
    elif mode == "finish":
        opened(folder/("original.blend" if route == "native" else "original.glb"))
        stage(sheet, route == "helper")
        still(sheet, folder/"lit.png")
    elif mode in ("verify", "plates"):
        result = {}
        for state in ("revised", "original"):
            opened(folder/(state+".glb"))
            result[state] = audit_import(sheet)
        with (folder/"import.json").open("x", encoding="utf-8") as file:
            json.dump(result, file, allow_nan=False)
        if mode == "plates":
            plates(sheet, folder, route)
    else:
        raise ValueError("unknown operation")
    print("COMPARISON_WORKER_OK", mode)


if __name__ == "__main__":
    main()
