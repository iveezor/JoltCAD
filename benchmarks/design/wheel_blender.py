"""Verify every joint-batched Jeep vertex against its analytic no-slip path.
Run blender --background --factory-startup --python-exit-code 2 --python
benchmarks/design/wheel_blender.py -- BUNDLE_DIR NEW_REPORT.json
"""
from math import cos, pi, sin
from pathlib import Path
import json
import sys
import time
import bpy
import numpy as np

out, report = map(Path, sys.argv[sys.argv.index("--")+1:])
manifest = json.loads((out/"manifest.json").read_bytes())
ranges = json.loads((out/"ranges.json").read_bytes())
assert manifest["profile"] == "joint"
assert len(ranges) == manifest["objects"] == 1480
assert sum(part["triangles"] for part in ranges.values()) == 268164
groups = {}
for record in ranges.values():
    assert groups.setdefault(record["mesh"], record["joint"]) == record["joint"]
assert len(groups) == manifest["groups"] == 72
radius=.3875

def expected(joint,vertices,f):
    turns=min(f/12,2)-max(0,min(1,(f-30)/24))
    delta=[0,-turns*2*pi*radius,0]
    if joint=="Chassis":
        return vertices+delta
    hub=np.array([.83 if joint[-1]=="P" else -.83,-1.534 if joint[-2]=="F" else 1.43,radius])
    a=2*pi*turns+(pi/2*min(1,max(0,(f-54)/6)) if joint=="RollFP" else 0)
    if joint.startswith("Mount"):
        a=0
    b=pi/12*max(0,(f-60)/12) if joint[-2]=="F" else 0
    rx=np.array([[1,0,0],[0,cos(a),-sin(a)],[0,sin(a),cos(a)]])
    rz=np.array([[cos(b),-sin(b),0],[sin(b),cos(b),0],[0,0,1]])
    return (vertices-hub)@(rz@rx).T+hub+delta

def points(obj):
    v=np.empty(len(obj.data.vertices)*3,dtype="f")
    obj.data.vertices.foreach_get("co",v)
    t=np.array(obj.matrix_world,dtype=float)
    return v.reshape(-1,3)@t[:3,:3].T+t[:3,3]

bpy.ops.wm.read_factory_settings(use_empty=True)
t=time.perf_counter()
assert "FINISHED" in bpy.ops.import_scene.gltf(filepath=str(out/"Model.glb"),merge_vertices=False)
imported=time.perf_counter()-t
sc=bpy.context.scene
bones=[o for o in sc.objects if o.type=="ARMATURE"]
assert len(bones)==1 and len(bones[0].data.bones)==10
helpers={b.custom_shape for b in bones[0].pose.bones if b.custom_shape}
meshes=[o for o in sc.objects if o.type=="MESH" and o not in helpers and not o.hide_render]
assert len(meshes)==72 and sc.render.fps==24
assert sum(len(o.data.loop_triangles) for o in meshes)==268164
start=int(min(a.frame_range[0] for a in bpy.data.actions))
assert int(max(a.frame_range[1] for a in bpy.data.actions))-start==72
members={}
for mesh in meshes:
    joint=groups[mesh.name]
    used={mesh.vertex_groups[g.group].name for v in mesh.data.vertices for g in v.groups if g.weight>0.0}
    assert used=={joint}, (mesh.name,used,joint)
    members.setdefault(joint,[]).append(mesh)
assert len(members)==9
rest={j:np.concatenate([points(o) for o in objects]) for j,objects in members.items()}
peak=dict.fromkeys(members,0)
for step in range(289):
    frame=step/4
    sc.frame_set(start+int(frame),subframe=frame%1)
    deps=bpy.context.evaluated_depsgraph_get()
    for joint,objects in members.items():
        vertices=np.concatenate([points(o.evaluated_get(deps)) for o in objects])
        errors=np.linalg.norm(vertices-expected(joint,rest[joint],frame),axis=1)
        peak[joint]=max(peak[joint],float(errors.max())*1000)
result=dict(objects=len(ranges),groups=len(meshes),triangles=manifest["triangles"],joints=10,
    samples=289,vertices_per_frame=sum(map(len,rest.values())),peak_mm=max(peak.values()),
    per_joint_mm=peak,import_seconds=imported,blender=bpy.app.version_string)
assert result["peak_mm"]<.1,result
with report.open("x") as file:
    json.dump(result,file,indent=2)
print("Verified joint delivery",result)
