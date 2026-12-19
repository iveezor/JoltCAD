"""One-way, absolute-deflection tessellation. No reconstruction of solids from triangles."""
import math

import cadquery as cq
import numpy as np
import trimesh
from OCP.BRep import BRep_Tool
from OCP.BRepAdaptor import BRepAdaptor_Surface
from OCP.BRepMesh import BRepMesh_IncrementalMesh
from OCP.GeomAPI import GeomAPI_ProjectPointOnSurf
from OCP.gp import gp_Pnt
from OCP.TopAbs import TopAbs_REVERSED
from OCP.TopLoc import TopLoc_Location

from .common import MAX_TRIANGLES, number, require
from .kernel import bounds


def support_deviation(face, triangles):
    """Evaluate chord midpoints and centroids against the originating supporting surface."""
    kind = face.geomType()
    if kind == "PLANE":
        return 0., 0
    samples = np.concatenate([triangles.mean(axis=1)] +
                             [(triangles[:, i] + triangles[:, i - 1]) / 2 for i in range(3)])
    if kind in ("SPHERE", "CYLINDER"):
        surface = BRepAdaptor_Surface(face.wrapped)
        curved = surface.Cylinder() if kind == "CYLINDER" else surface.Sphere()
        rel = samples - curved.Location().Coord()
        if kind == "CYLINDER":
            axis = np.array(curved.Axis().Direction().Coord())
            rel -= (rel @ axis)[:, None] * axis
        errors = np.abs(np.linalg.norm(rel, axis=1) - curved.Radius())
        return float(errors.max()), len(samples)
    projector = GeomAPI_ProjectPointOnSurf()
    projector.Init(BRep_Tool.Surface_s(face.wrapped), *face.uvBounds(), 1e-9)
    errors = []
    for point in samples[::max(1, math.ceil(len(samples) / 2048))]:
        projector.Perform(gp_Pnt(*point))
        if projector.IsDone() and projector.NbPoints():
            errors.append(projector.LowerDistance())
        else:
            errors.append(face.distance(cq.Vertex.makeVertex(*point)))
    return max(errors, default=0.), len(errors)


def tessellate(body, chord, angle):
    number(chord, "chord in mm", 1e-4, 100)
    number(angle, "angle in degrees", 1, 60)
    box = bounds(body.shape)
    span = max(box[i + 3] - box[i] for i in range(3))
    for attempt in range(5):
        deflection = chord * .5**attempt
        require(span / deflection <= 1e6 or all(f.geomType() == "PLANE" for f in body.faces.values()),
                "chord too small relative to part size")
        shape = body.shape.copy(mesh=False)
        # CadQuery's convenience tessellator uses relative error. Set OCCT's
        # isRelative and isInParallel flags explicitly and extract each face.
        mesh = BRepMesh_IncrementalMesh(shape.wrapped, deflection, False, math.radians(angle), False)
        require(mesh.IsDone(), "OCCT tessellation failed")
        vertices, faces, total, offset = [], [], 0, 0
        deviation, measured, count = 0., 0., 0
        for face in shape.Faces():
            loc = TopLoc_Location()
            poly = BRep_Tool.Triangulation_s(face.wrapped, loc)
            require(poly and poly.NbTriangles(), "missing face triangulation")
            total += poly.NbTriangles()
            require(total <= MAX_TRIANGLES, "mesh budget exceeded, increase chord or angle")
            tr = loc.Transformation()
            vs = np.array([poly.Node(i).Transformed(tr).Coord() for i in range(1, poly.NbNodes() + 1)])
            fs = np.array([t.Get() for t in poly.Triangles()], dtype=np.int64) - 1
            if face.wrapped.Orientation() == TopAbs_REVERSED:
                fs = fs[:, ::-1]
            gap, samples = support_deviation(face, vs[fs])
            measured = max(measured, gap)
            count += samples
            deviation = max(deviation, poly.Deflection())
            vertices.append(vs)
            faces.append(fs + offset)
            offset += len(vs)
        if max(deviation, measured) <= chord:
            break
    require(max(deviation, measured) <= chord, f"failed chord check at {chord:g} mm")
    out = trimesh.Trimesh(np.vstack(vertices), np.vstack(faces), process=False)
    out.merge_vertices(digits_vertex=9)
    # A pole on a sphere or cone collapses a parametric triangle to an edge.
    out.update_faces(out.nondegenerate_faces(height=1e-12))
    out.remove_unreferenced_vertices()
    require(out.is_watertight and out.is_winding_consistent and out.volume > 0,
            "tessellation is not closed and outward, adjust chord")
    return out, {"triangles": len(out.faces), "chord_mm": chord, "angle_deg": angle,
                 "occt_deflection_mm": deviation, "sampled_support_error_mm": measured,
                 "support_samples": count, "mesh_volume_mm3": float(out.volume),
                 "volume_delta_mm3": float(out.volume) - body.volume,
                 "uncertainty": "absolute OCCT deflection plus sampled surface checks, no global error proof"}


def tessellate_all(instances, chord, angle):
    meshes, reports = {}, {}
    total = 0
    for key, inst in instances.items():
        meshes[key], reports[key] = tessellate(inst.body, chord, angle)
        total += len(meshes[key].faces)
        require(total <= MAX_TRIANGLES, "assembly triangle limit exceeded")
    return meshes, reports


def float32_error(vertices, faces, rounded=None):
    """Maximum rounding movement, or None if rounding collapses topology or flips a face."""
    if rounded is None:
        rounded = vertices.astype(np.float32)
    if len(np.unique(rounded, axis=0)) != len(vertices):
        return None
    before, after = vertices[faces], rounded[faces].astype(float)
    original = np.cross(before[:, 1] - before[:, 0], before[:, 2] - before[:, 0])
    converted = np.cross(after[:, 1] - after[:, 0], after[:, 2] - after[:, 0])
    if np.any(np.einsum("ij,ij->i", original, converted) <= 0):
        return None
    return float(np.linalg.norm(vertices - rounded, axis=1).max())


def glb(path, meshes):
    scene = trimesh.Scene(base_frame="__JoltCAD__")
    errors = {}
    for key, mesh in meshes.items():
        copy = mesh.copy()
        # JoltCAD has Z up, front -Y. glTF has Y up, front +Z. Both are right-handed.
        copy.apply_transform([[.001, 0, 0, 0], [0, 0, .001, 0], [0, -.001, 0, 0], [0, 0, 0, 1]])
        # Store local coordinates near zero so tiny features on a distant occurrence
        # survive float32. Preserve world placement in the separate node transform.
        transform = np.eye(4)
        transform[:3, 3] = copy.bounds.mean(axis=0)
        copy.apply_translation(-transform[:3, 3])
        error = float32_error(copy.vertices, copy.faces)
        require(error is not None, f"float32 GLB conversion collapses geometry for {key}")
        errors[key] = error * 1000
        scene.add_geometry(copy, node_name=key, geom_name=key, transform=transform)
    path.write_bytes(trimesh.exchange.gltf.export_glb(scene, include_normals=False))
    return {"unit": "m", "local_vertex_rounding_mm": errors}


def jolt(path, meshes):
    """Per-corner UV islands make vertical and horizontal triangles equally importable."""
    rows = []
    size = 0
    names, errors = {}, {}
    for i, (key, mesh) in enumerate(meshes.items(), 1):
        if len(mesh.faces) * 4 + 1 > 65536:
            return {"omitted": "mesh exceeds the JoltCAD 65,536-field command limit"}
        error = float32_error(mesh.vertices / 1000, mesh.faces)
        if error is None:
            return {"omitted": "conversion to float32 metres collapses or flips geometry"}
        errors[key] = error * 1000
        xyz = (mesh.triangles / 1000).astype(np.float32)
        names[key] = f"p{i}_{key.replace('/', '.')}"[:64]
        parts = ["mesh", names[key]]
        side = math.ceil(math.sqrt(len(mesh.faces)))
        for j, tri in enumerate(xyz):
            for p, (u, v) in zip(tri, [(.05, .05), (.95, .05), (.05, .95)]):
                parts.append(",".join(f"{a:.9g}" for a in (*p, (j % side + u) / side, (j // side + v) / side)))
        parts.append("/")
        parts.extend(f"{j},{j+1},{j+2}" for j in range(0, 3 * len(xyz), 3))
        rows.append(" ".join(parts))
        size += len(rows[-1]) + 1
        if size + 8 > 4 * 1024**2:
            return {"omitted": "exceeds JoltCAD 4 MiB command file limit"}
    path.write_text("\n".join([*rows, "require", ""]), encoding="ascii", newline="\n")
    return {"objects": names, "unit": "m", "vertex_rounding_mm": errors,
            "representation": "float32 triangles with separate UV islands"}
