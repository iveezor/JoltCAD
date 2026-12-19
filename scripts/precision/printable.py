"""Mesh-only print preparation, diagnostic screens and deterministic Core 3MF packaging."""
import io
import json
import math
import struct
import zipfile
from itertools import combinations
from xml.sax.saxutils import quoteattr

import lib3mf
import manifold3d as m3d
import numpy as np
import trimesh
from scipy import ndimage
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components

from .common import MAX_INSTANCES, MAX_TRIANGLES, UNITS, number, require
from .mesh import float32_error

UP = {"z": (0, 0, 1), "-z": (0, 0, -1), "x": (1, 0, 0),
      "-x": (-1, 0, 0), "y": (0, 1, 0), "-y": (0, -1, 0)}


def check_glb(doc, size):
    require(not any("uri" in item for group in ("buffers", "images") for item in doc.get(group, [])),
            "external or embedded URI resources are unsupported")
    require(not doc.get("skins") and not doc.get("animations") and not doc.get("extensionsRequired"),
            "use an unanimated, self-contained, uncompressed GLB")
    require(len(doc["buffers"]) == 1 and 0 < doc["buffers"][0]["byteLength"] <= size,
            "expected one embedded GLB buffer")
    require(all(p.get("mode", 4) == 4 and not p.get("targets")
                for m in doc.get("meshes", []) for p in m["primitives"]), "expected static GLB triangles")
    require(all("sparse" not in a and 0 < a["count"] <= MAX_TRIANGLES * 3 for a in doc["accessors"]),
            "unsupported sparse or oversized GLB accessor")
    nodes = doc["nodes"]
    require(0 < len(nodes) <= 512, "GLB must contain 1 to 512 nodes")
    parents = {}
    for i, node in enumerate(nodes):
        for child in node.get("children", []):
            require(type(child) is int and 0 <= child < len(nodes) and child not in parents,
                    "invalid GLB child or multiple parents")
            parents[child] = i
    for i in range(len(nodes)):
        visited = set()
        while i in parents:
            require(i not in visited and len(visited) < 64, "cyclic or excessively deep GLB hierarchy")
            visited.add(i)
            i = parents[i]


def mesh_source(path, unit):
    data = path.read_bytes()
    stream = io.BytesIO(data)
    if path.suffix.lower() == ".stl":
        require(unit in UNITS, "an STL requires explicit --unit mm|cm|m|in")
        mesh = trimesh.load_mesh(stream, file_type="stl", process=False)
        mesh.apply_scale(UNITS[unit])
    else:
        require(unit is None, "GLB units are metres, omit --unit")
        require(len(data) >= 20, "truncated GLB header")
        magic, version, length, size, kind = struct.unpack_from("<4sIII4s", data, 0)
        require(magic == b"glTF" and version == 2 and length == len(data)
                and kind == b"JSON" and size <= 4 * 1024**2 and 20 + size <= length,
                "invalid or oversized GLB header")
        check_glb(json.loads(data[20:20 + size]), length)
        scene = trimesh.load_scene(stream, file_type="glb", process=False, skip_materials=True)
        require(sum(len(scene.geometry[scene.graph[k][1]].faces) for k in scene.graph.nodes_geometry)
                <= MAX_TRIANGLES, "GLB instance triangle budget exceeded")
        mesh = scene.to_mesh()
        mesh.apply_transform([[1000, 0, 0, 0], [0, 0, -1000, 0], [0, 1000, 0, 0], [0, 0, 0, 1]])
    require(0 < len(mesh.faces) <= MAX_TRIANGLES, "mesh must have 1 to 250000 triangles")
    require(np.isfinite(mesh.vertices).all() and np.abs(mesh.vertices).max() <= 1e6,
            "invalid coordinates or mesh outside +/-1 km")
    mesh.merge_vertices(digits_vertex=9, merge_tex=True, merge_norm=True)
    mesh.remove_unreferenced_vertices()
    return mesh


def fan_check(mesh):
    """Every corner must be in one circular fan per vertex, including at pinch points."""
    edges = mesh.edges
    # Match each directed half-edge to the half-edge in the adjacent face.
    order = np.lexsort(edges.T)
    reverse = np.lexsort(edges[:, ::-1].T)
    require(np.array_equal(edges[order], edges[reverse, ::-1]), "mesh has inconsistent winding")
    adjacent = reverse // 3 * 3 + (reverse + 1) % 3
    links = coo_matrix((np.ones(len(order), dtype=np.int8), (order, adjacent)),
                       shape=(len(order), len(order)))
    fans = connected_components(links, directed=False, return_labels=False)
    require(fans == len(mesh.vertices), "non-manifold vertex or disconnected vertex fan")


def manifold(mesh):
    require(mesh.is_watertight and mesh.is_winding_consistent and mesh.volume > 0,
            "expected an outward, closed oriented mesh")
    fan_check(mesh)
    item = m3d.Manifold(m3d.Mesh64(np.ascontiguousarray(mesh.vertices, dtype=np.float64),
                                   np.ascontiguousarray(mesh.faces, dtype=np.uint64)))
    require(item.status() == m3d.Error.NoError and not item.is_empty(), "manifold verification failed")
    return item


def split_solids(mesh, repair):
    """Group negative cavity boundaries with their enclosing object, never fill a sealed void."""
    require(mesh.is_watertight and mesh.is_winding_consistent,
            "open or non-manifold mesh, repair only supports triangular and quadrilateral gaps")
    fan_check(mesh)
    shells = mesh.split(only_watertight=False, repair=False)
    require(1 <= len(shells) <= MAX_INSTANCES, "too many disconnected shells")
    positive = []
    for shell in shells:
        copy = shell.copy()
        if copy.volume < 0:
            copy.invert()
        positive.append(manifold(copy))
    parents = [[] for _ in shells]
    for i, j in combinations(range(len(shells)), 2):
        if abs(shells[i].volume) > abs(shells[j].volume):
            i, j = j, i
        a, b = shells[i].bounds, shells[j].bounds
        if np.any(a[0] > b[1]) or np.any(b[0] > a[1]):
            continue
        overlap = (positive[i] ^ positive[j]).volume()
        if overlap > 0:
            require(math.isclose(overlap, abs(shells[i].volume), rel_tol=1e-8),
                    "partially intersecting shells, resolve the overlap before printing")
            parents[i].append(j)
    for shell, containers in zip(shells, parents):
        if (shell.volume < 0) != bool(len(containers) % 2):
            require(repair, "inverted shell, use --repair on a copy")
            shell.invert()
    solids = []
    for i, shell in enumerate(shells):
        if shell.volume > 0:
            cavities = [child for child, containing in zip(shells, parents)
                        if i in containing and len(containing) == len(parents[i]) + 1]
            solids.append(trimesh.util.concatenate([shell, *cavities]))
    return solids


def mesh_wall(mesh):
    """Use identical deterministic ray samples before and after a repair, even on open meshes."""
    usable = np.flatnonzero(mesh.area_faces > 1e-18)
    if not len(usable):
        return None
    indices = usable[np.linspace(0, len(usable) - 1, min(len(usable), 256), dtype=int)]
    normals = mesh.face_normals[indices]
    starts = mesh.triangles_center[indices]
    eps = max(1e-8, mesh.scale * 1e-9)
    tri, ray, points = mesh.ray.intersects_id(starts - eps * normals, -normals,
                                              return_locations=True, multiple_hits=False)
    if not len(tri):
        return None
    opposed = np.einsum("ij,ij->i", mesh.face_normals[tri], normals[ray]) < -.9
    distances = np.linalg.norm(points - starts[ray], axis=1)
    measured = distances[opposed & (distances > eps)]
    return float(measured.min()) if len(measured) else None


def mesh_stats(mesh):
    counts = np.bincount(mesh.edges_unique_inverse)
    boundary = mesh.edges_unique[counts == 1]
    open_loops = len(trimesh.graph.connected_components(boundary, engine="scipy")) if len(boundary) else 0
    closed = bool(mesh.is_watertight and mesh.is_winding_consistent)
    return {"triangles": len(mesh.faces), "closed_and_oriented": closed, "boundary_edges": len(boundary),
            "boundary_components": open_loops, "nonmanifold_edges": int((counts > 2).sum()),
            "through_handles": int(mesh.body_count - mesh.euler_number // 2) if closed else None,
            "signed_volume_mm3": float(mesh.volume), "minimum_sampled_wall_mm": mesh_wall(mesh)}


def prepare_copy(mesh, repair):
    before = mesh_stats(mesh)
    copy = mesh.copy()
    if repair:
        copy.update_faces(copy.nondegenerate_faces(height=1e-9) & copy.unique_faces())
        copy.remove_unreferenced_vertices()
        require(len(copy.faces) > 0, "repair removed all triangles")
        trimesh.repair.fix_winding(copy)
        if not copy.is_watertight:
            trimesh.repair.fill_holes(copy, use_fan=False)
            trimesh.repair.fix_winding(copy)
    else:
        require(copy.nondegenerate_faces(height=1e-9).all() and copy.unique_faces().all(),
                "degenerate or duplicate triangles, try --repair")
    solids = split_solids(copy, repair)
    after = mesh_stats(trimesh.util.concatenate(solids))

    def delta(field):
        a, b = before[field], after[field]
        return b - a if a is not None and b is not None else None

    return {f"shell_{i}": s for i, s in enumerate(solids, 1)}, {
        "repair_requested": repair, "before": before, "after": after,
        "delta": {k: delta(k) for k in ("boundary_components", "boundary_edges", "through_handles",
                                       "signed_volume_mm3", "minimum_sampled_wall_mm", "triangles")},
        "uncertainty": "open or inverted signed volumes are diagnostic only. Opposed-ray samples can miss thin regions"}


def orientation(meshes, up, angle):
    axis = np.array(UP[up])
    rotation = trimesh.geometry.align_vectors(axis, [0, 0, 1])
    low = min(float(np.min(mesh.vertices @ axis)) for mesh in meshes.values())
    rotation[2, 3] = -low
    totals = {}
    threshold = -math.sin(math.radians(angle))
    for name, mesh in meshes.items():
        plate = np.max(mesh.triangles @ axis, axis=1) <= low + 1e-7
        steep = (mesh.face_normals @ axis < threshold - 1e-12) & ~plate
        totals[name] = {"overhang_area_mm2": float(mesh.area_faces[steep].sum()),
                        "overhang_triangles": int(steep.sum()),
                        "plate_contact_mm2": float(mesh.area_faces[plate].sum())}
    return rotation, totals


def drainage(mesh, solid, resolution=32):
    """Flood each air layer from below and from the sides. Gravity cannot climb out of a cup."""
    lo, hi = mesh.bounds
    pitch = (hi - lo) / resolution
    levels = lo[2] + pitch[2] * (np.arange(resolution) + .5)
    occupied = np.zeros((resolution, resolution + 2, resolution + 2), dtype=bool)
    for i in range(resolution):
        for j in range(resolution):
            x, y = lo[:2] + pitch[:2] * [i + .5, j + .5]
            hits = solid.ray_cast([x, y, lo[2] - pitch[2]], [x, y, hi[2] + pitch[2]])
            for hit in hits:
                if hit.crossing:
                    occupied[:, i+1, j+1] ^= levels > hit.position[2]
    reachable = np.ones_like(occupied[0])
    trapped = 0
    for layer in occupied:
        reachable = ndimage.binary_propagation(reachable & ~layer, mask=~layer)
        trapped += int((~layer & ~reachable).sum())
    shells = mesh.split(only_watertight=False, repair=False)
    sealed = sum(1 for s in shells if s.volume < 0)
    return {"sealed_cavities": sealed, "boundary_shells": len(shells),
            "gravity_trap_estimate_mm3": float(trapped * np.prod(pitch)),
            "risk_detected": bool(sealed or trapped), "grid_cell_mm": pitch.tolist(),
            "uncertainty": "sampled gravity flow toward -Z in free space. Narrow drains and pockets can be missed"}


def print_review(meshes, up, angle):
    number(angle, "overhang degrees from vertical", 0, 90)
    options = {}
    for axis in (UP if up == "auto" else [up]):
        transform, metrics = orientation(meshes, axis, angle)
        score = (sum(r["overhang_area_mm2"] for r in metrics.values()),
                 -sum(r["plate_contact_mm2"] for r in metrics.values()))
        options[axis] = (score, transform, metrics)
    chosen = min(options, key=lambda k: options[k][0])
    _, transform, metrics = options[chosen]
    result = {}
    for key, mesh in meshes.items():
        item = mesh.copy().apply_transform(transform)
        solid = manifold(item)
        metrics[key].update(manifold=True, volume_mm3=float(item.volume), triangles=len(item.faces),
                            drainage=drainage(item, solid), through_handles=int(item.body_count - item.euler_number // 2))
        result[key] = item
    return result, {"up": chosen, "overhang_limit_deg_from_vertical": angle, "objects": metrics,
                    "transform_mm": transform.tolist(), "inverse_transform_mm": np.linalg.inv(transform).tolist(),
                    "scope": "per-object manifold and sampled drainage review, no process or clearance certification"}


TYPES = ('<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
         '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
         '<Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>')
RELS = ('<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
        '<Relationship Id="rel0" Target="/3D/3dmodel.model" '
        'Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>')


def write_3mf(path, meshes):
    model = io.StringIO()
    model.write('<model unit="millimeter" xml:lang="en-US" '
                'xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources>')
    for i, (key, mesh) in enumerate(meshes.items(), 1):
        model.write(f'<object id="{i}" name={quoteattr(key)} type="model"><mesh><vertices>')
        for x, y, z in mesh.vertices:
            model.write(f'<vertex x="{x:.17g}" y="{y:.17g}" z="{z:.17g}"/>')
        model.write('</vertices><triangles>')
        for a, b, c in mesh.faces:
            model.write(f'<triangle v1="{a}" v2="{b}" v3="{c}"/>')
        model.write('</triangles></mesh></object>')
    model.write('</resources><build>')
    for i in range(1, len(meshes) + 1):
        model.write(f'<item objectid="{i}"/>')
    model.write('</build></model>')
    with zipfile.ZipFile(path, "x") as archive:
        for key, body in [("[Content_Types].xml", TYPES), ("_rels/.rels", RELS), ("3D/3dmodel.model", model.getvalue())]:
            archive.writestr(zipfile.ZipInfo(key), body, compress_type=zipfile.ZIP_DEFLATED)
    # Independent Core 3MF parser, not the XML writer above.
    checked = lib3mf.get_wrapper().CreateModel()
    reader = checked.QueryReader("3mf")
    reader.SetStrictModeActive(True)
    reader.ReadFromFile(str(path))
    require(checked.GetUnit() == lib3mf.ModelUnit.MilliMeter, "3MF unit mismatch")
    it = checked.GetMeshObjects()
    loaded, rounding = {}, {}
    while it.MoveNext():
        item = it.GetCurrentMeshObject()
        require(item.IsValid() and item.IsManifoldAndOriented(), "lib3mf rejected mesh topology")
        key = item.GetName()
        original = meshes[key]
        require(item.GetVertexCount() == len(original.vertices), "3MF lost vertices")
        points = np.array([p.Coordinates[:] for p in item.GetVertices()])
        error = float32_error(original.vertices, original.faces, points)
        require(error is not None and error <= max(1., np.abs(original.vertices).max()) * 2e-7,
                f"lib3mf reimport collapsed or displaced vertices on {key}")
        rounding[key] = error
        loaded[key] = item.GetTriangleCount()
    require(loaded == {k: len(m.faces) for k, m in meshes.items()}, "3MF round trip lost geometry")
    return {"unit": "millimeter", "lib3mf_verified": True, "lib3mf_vertex_rounding_mm": rounding,
            "warnings": reader.GetWarningCount()}
