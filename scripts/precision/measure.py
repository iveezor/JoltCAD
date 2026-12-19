"""Properties integrated on B-reps. Explicitly distinguish sampled wall and draft screens."""
from collections import Counter
from itertools import product
from math import asin, degrees, isclose, pi

import cadquery as cq
import numpy as np
from OCP.BRepAdaptor import BRepAdaptor_Surface
from OCP.BRepClass import BRepClass_FaceClassifier
from OCP.BRepClass3d import BRepClass3d_SolidClassifier
from OCP.gp import gp_Lin, gp_Pnt, gp_Pnt2d
from OCP.IntCurvesFace import IntCurvesFace_ShapeIntersector
from OCP.TopAbs import TopAbs_IN, TopAbs_ON, TopAbs_OUT

from .common import array, direction, fields, require, table
from .kernel import area, boolean_op, bounds, kernel_tolerance, volume_props


def face_info(face):
    kind = face.geomType()
    adaptor = BRepAdaptor_Surface(face.wrapped)
    info = {"type": kind, "area_mm2": area(face)}
    if kind == "PLANE":
        info["normal"] = face.normalAt().toTuple()
    elif kind in ("CYLINDER", "SPHERE"):
        surface = adaptor.Cylinder() if kind == "CYLINDER" else adaptor.Sphere()
        info.update(radius_mm=surface.Radius(), origin_mm=surface.Location().Coord())
        if kind == "CYLINDER":
            info["axis"] = surface.Axis().Direction().Coord()
    elif kind in ("BSPLINE", "BEZIER"):
        surface = adaptor.BSpline() if kind == "BSPLINE" else adaptor.Bezier()
        info["rational"] = surface.IsURational() or surface.IsVRational()
    return info


def properties(body, tol):
    shape = body.shape
    props, error = volume_props(shape)
    center = props.CentreOfMass().Coord()
    box = bounds(shape)
    actual = kernel_tolerance(shape)
    result = {"bounds_mm": box, "size_mm": [b - a for a, b in zip(box, box[3:])],
              "volume_mm3": props.Mass(), "integration_relative_error_estimate": error,
              "area_mm2": area(shape), "centroid_mm": center, "shells": len(shape.Shells()),
              "kernel_tolerance_mm": actual, "within_model_tolerance": actual <= tol * (1 + 1e-7),
              "edge_types": dict(Counter(e.geomType() for e in shape.Edges())),
              "faces": {k: face_info(v) for k, v in body.faces.items()}}
    if body.density is not None:
        inertia = props.MatrixOfInertia()
        result.update(density_kg_m3=body.density, center_of_gravity_mm=center,
                      mass_kg=props.Mass() * body.density * 1e-9,
                      inertia_at_cog_kg_m2=[[inertia.Value(i, j) * body.density * 1e-15
                                             for j in range(1, 4)] for i in range(1, 4)])
    return result


def mass_summary(records):
    masses = [v.get("mass_kg") for v in records.values()]
    if None in masses:
        return {"mass_kg": None, "reason": "set density_kg_m3 on every included part for assembly mass"}
    centers = [v["center_of_gravity_mm"] for v in records.values()]
    return {"mass_kg": sum(masses), "center_of_gravity_mm": np.average(centers, axis=0, weights=masses).tolist(),
            "method": "sum of uniform-density instances, overlapping volumes counted separately"}


def surface_samples(face, tol, steps):
    u0, u1, v0, v1 = face.uvBounds()
    # Include symmetry extrema on cylinders rather than center samples only.
    fractions = np.unique(np.round(np.r_[np.linspace(.04, .96, steps), .25, .5, .75], 12))
    for i, j in product(fractions, repeat=2):
        u, v = u0 + float(i) * (u1 - u0), v0 + float(j) * (v1 - v0)
        if BRepClass_FaceClassifier(face.wrapped, gp_Pnt2d(u, v), tol).State() == TopAbs_IN:
            yield face.normalAt(u, v)


def analytic_wall(body):
    """Recognize complete simple solids, including after rigid placement and STEP import."""
    faces = list(body.faces.values())
    types = Counter(f.geomType() for f in faces)
    expected = minimum = None
    if types == {"PLANE": 6} and len(body.shape.Vertices()) == 8 and len(body.shape.Edges()) == 12:
        if not all(e.geomType() == "LINE" for e in body.shape.Edges()):
            return None
        directions, lengths = [], []
        while faces:
            first = faces.pop()
            normal = first.normalAt()
            mate = next((f for f in faces if f.normalAt().dot(normal) < -1 + 1e-12), None)
            if mate is None or any(abs(normal.dot(n)) > 1e-10 for n in directions):
                return None
            directions.append(normal)
            lengths.append(abs((first.Center() - mate.Center()).dot(normal)))
            faces.remove(mate)
        expected, minimum = float(np.prod(lengths)), min(lengths)
    elif types in ({"CYLINDER": 1, "PLANE": 2}, {"CYLINDER": 2, "PLANE": 2}):
        cylinders = [BRepAdaptor_Surface(f.wrapped).Cylinder() for f in faces if f.geomType() == "CYLINDER"]
        caps = [f for f in faces if f.geomType() == "PLANE"]
        axis = cq.Vector(cylinders[0].Axis().Direction())
        vectors = [cq.Vector(c.Axis().Direction()) for c in cylinders] + [f.normalAt() for f in caps]
        if any(abs(axis.dot(n)) < 1 - 1e-12 for n in vectors):
            return None
        centers = [cq.Vector(c.Location()) for c in cylinders]
        if (centers[0] - centers[-1]).cross(axis).Length > 1e-8:
            return None
        radii = sorted(c.Radius() for c in cylinders)
        height = abs((caps[0].Center() - caps[1].Center()).dot(axis))
        outer, inner = radii[-1], radii[0] if len(radii) == 2 else 0.
        expected = pi * (outer**2 - inner**2) * height
        minimum = min(height, outer - inner if inner else 2 * outer)
    elif types == {"SPHERE": 1}:
        radius = BRepAdaptor_Surface(faces[0].wrapped).Sphere().Radius()
        expected, minimum = 4 * pi * radius**3 / 3, 2 * radius
    return minimum if expected is not None and isclose(expected, body.volume, rel_tol=1e-9) else None


def wall(body, tol, steps):
    require(len(body.faces) * (steps + 3)**2 <= 30_000, "wall grid too large for this part")
    inter = IntCurvesFace_ShapeIntersector()
    inter.Load(body.shape.wrapped, tol)
    names = {face: key for key, face in body.faces.items()}
    minimum, witness, samples = None, None, 0
    for key, face in body.faces.items():
        for n, p in surface_samples(face, tol, steps):
            inter.Perform(gp_Lin(p.toPnt(), (-n).toDir()), tol, 4e6)
            if not inter.IsDone() or not inter.NbPnt():
                continue
            i = min(range(1, inter.NbPnt() + 1), key=inter.WParameter)
            d = inter.WParameter(i)
            opposite = cq.Face(inter.Face(i))
            other, q = opposite.normalAt(inter.UParameter(i), inter.VParameter(i))
            if n.dot(other) > -.9 or d <= tol:
                continue
            samples += 1
            if minimum is None or d < minimum:
                minimum = d
                witness = {"from": key, "to": names.get(opposite), "points_mm": [p.toTuple(), q.toTuple()]}
    analytic = analytic_wall(body)
    return {"analytic_minimum_mm": analytic, "minimum_observed_mm": minimum, "samples": samples, "witness": witness,
            "method": "inward normal rays to first opposed B-rep face (normal dot <= -0.9)",
            "uncertainty": "sampled upper bound only, narrow or oblique walls may be missed"}


def draft(body, axis, tol, steps, labels):
    pull = cq.Vector(axis)
    results = {}
    require(len(labels) * (steps + 3)**2 <= 30_000, "draft grid too large for this part")
    for label in labels:
        f = body.face(label)
        flat = f.geomType() == "PLANE"
        normals = [f.normalAt()] if flat else [n for n, _ in surface_samples(f, tol, steps)]
        angles = [degrees(asin(max(-1., min(1., n.dot(pull))))) for n in normals]
        results[label] = {"min_deg": min(angles, default=None), "max_deg": max(angles, default=None),
                          "method": "plane" if flat else "sampled normals", "samples": len(angles)}
    return {"axis": axis, "faces": results}


def signed_distance(body, point, tol):
    state = BRepClass3d_SolidClassifier(body.shape.wrapped, gp_Pnt(*point), tol).State()
    require(state in (TopAbs_IN, TopAbs_OUT, TopAbs_ON), "indeterminate solid classification")
    boundary = cq.Compound.makeCompound(body.shape.Shells())
    d = boundary.distance(cq.Vertex.makeVertex(*point))
    signed = 0. if state == TopAbs_ON or d <= tol else (-d if state == TopAbs_IN else d)
    return {"point_mm": point, "signed_distance_mm": signed}


def section(body, at, normal, tol):
    plane = cq.Face.makePlane(basePnt=at, dir=normal)
    cut = cq.Shape.cast(boolean_op("common", body.shape, plane, tol).Shape())
    return {"origin_mm": at, "normal": normal, "area_mm2": area(cut),
            "perimeter_mm": sum(e.Length() for e in cut.Edges()), "regions": len(cut.Faces()),
            "loops": len(cut.Wires()), "curves": dict(Counter(e.geomType() for e in cut.Edges()))}


def interference(a, b, tol):
    common = cq.Shape.cast(boolean_op("common", a.shape, b.shape, tol).Shape())
    v = volume_props(common)[0].Mass() if common.Solids() else 0.
    d = a.shape.distance(b.shape)
    state = "interfering" if v > tol**3 else "contact" if d <= tol else "clear"
    return {"volume_mm3": v, "clearance_mm": d, "state": state}


def measurements(data, instances, units):
    out = {}
    for key, item in table(data, "measurements", 64).items():
        kind, target = item["type"], item["instance"]
        require(target in instances, f"unknown measurement instance {target}")
        body = instances[target].body
        tol = units.tol
        steps = item.get("grid", 5)
        require(type(steps) is int and 3 <= steps <= 21, "grid must be an integer from 3 to 21")
        if kind == "section":
            fields(item, "type instance at normal", "at normal")
            result = section(body, units.xyz(item["at"]), direction(item["normal"]), tol)
        elif kind == "distance":
            fields(item, "type instance point", "point")
            result = signed_distance(body, units.xyz(item["point"]), tol)
        elif kind == "wall":
            fields(item, "type instance grid")
            result = wall(body, tol, steps)
        elif kind == "draft":
            fields(item, "type instance axis grid faces", "axis")
            labels = array(item.get("faces", list(body.faces)), "faces", 1, len(body.faces))
            result = draft(body, direction(item["axis"]), tol, steps, labels)
        else:
            require(kind == "interference", f"unsupported measurement {kind}")
            fields(item, "type instance other", "other")
            other = item["other"]
            require(other in instances and other != target, "interference needs two different instances")
            result = interference(body, instances[other].body, tol)
            result["other"] = other
        out[key] = {"type": kind, "instance": target, "tolerance_mm": tol, **result}
    return out
