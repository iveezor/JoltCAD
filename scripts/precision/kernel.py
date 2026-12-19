"""Double-precision B-reps and explicit, transactional feature replay in millimetres."""
from collections import Counter
from dataclasses import dataclass
from itertools import combinations
from math import radians

import cadquery as cq
from OCP.Bnd import Bnd_Box
from OCP.BRep import BRep_Tool
from OCP.BRepAlgoAPI import (
    BRepAlgoAPI_Check,
    BRepAlgoAPI_Common,
    BRepAlgoAPI_Cut,
    BRepAlgoAPI_Fuse,
)
from OCP.BRepBndLib import BRepBndLib
from OCP.BRepBuilderAPI import BRepBuilderAPI_NurbsConvert
from OCP.BRepFilletAPI import BRepFilletAPI_MakeChamfer, BRepFilletAPI_MakeFillet
from OCP.BRepGProp import BRepGProp
from OCP.BRepOffsetAPI import BRepOffsetAPI_DraftAngle, BRepOffsetAPI_MakeThickSolid
from OCP.BRepPrimAPI import BRepPrimAPI_MakePrism, BRepPrimAPI_MakeRevol
from OCP.GeomAbs import GeomAbs_Intersection
from OCP.gp import gp_Ax1, gp_Dir, gp_Pln, gp_Pnt
from OCP.GProp import GProp_GProps
from OCP.TopAbs import TopAbs_EDGE, TopAbs_FACE, TopAbs_VERTEX
from OCP.TopExp import TopExp_Explorer
from OCP.TopoDS import TopoDS
from OCP.TopTools import TopTools_ListOfShape

from .common import (
    MAX_FACES,
    Rejected,
    array,
    boolean,
    direction,
    fields,
    name,
    number,
    require,
    table,
)

Z = [0, 0, 1]
ORIGIN = [0, 0, 0]
OPERATIONS = {"add": BRepAlgoAPI_Fuse, "cut": BRepAlgoAPI_Cut, "common": BRepAlgoAPI_Common}


def bounds(shape):
    box = Bnd_Box()
    BRepBndLib.AddOptimal_s(shape.wrapped, box, False, False)
    return list(box.Get())


def volume_props(shape):
    props = GProp_GProps()
    error = BRepGProp.VolumeProperties_s(shape.wrapped, props, 1e-10, True)
    return props, error


def area(shape):
    props = GProp_GProps()
    BRepGProp.SurfaceProperties_s(shape.wrapped, props, 1e-10)
    return props.Mass()


def kernel_tolerance(shape):
    return max(BRep_Tool.MaxTolerance_s(shape.wrapped, kind)
               for kind in (TopAbs_VERTEX, TopAbs_FACE, TopAbs_EDGE))


def validate(shape, tol):
    solids = shape.Solids()
    require(len(solids) == 1, f"expected one solid, got {len(solids)} (empty, disjoint or zero thickness)")
    solid = solids[0]
    require(len(solid.Faces()) <= MAX_FACES, f"solid exceeds {MAX_FACES} faces")
    require(all(len(getattr(shape, k)()) == len(getattr(solid, k)()) for k in ("Vertices", "Edges", "Faces")),
            "loose geometry outside solid")
    require(solid.isValid() and all(s.Closed() for s in solid.Shells()), "open or invalid B-rep")
    # BRepCheck accepts some tangent cuts. Count oriented occurrences (including
    # both sides of periodic seams), skipping collapsed poles on spheres/cones.
    incidence = Counter()
    edges = TopExp_Explorer(solid.wrapped, TopAbs_EDGE)
    while edges.More():
        edge = TopoDS.Edge(edges.Current())
        if not BRep_Tool.Degenerated_s(edge):
            incidence[cq.Edge(edge)] += 1
        edges.Next()
    require(all(n == 2 for n in incidence.values()), "non-manifold edge or zero thickness")
    shells = solid.Shells()
    require(len(shells) <= 64, "too many enclosed shells")
    for a, b in combinations(shells, 2):
        require(a.distance(b) > tol, "touching shells or zero thickness")
    require(BRepAlgoAPI_Check(solid.wrapped).IsValid(), "short edge or self-intersecting B-rep")
    box = bounds(solid)
    require(max(map(abs, box)) <= 1e6, "solid outside +/-1 km modeling envelope")
    volume = volume_props(solid)[0].Mass()
    require(volume > tol**3 and min(box[i + 3] - box[i] for i in range(3)) > tol,
            "zero or sub-tolerance thickness")
    return solid, volume


def shape_list(shapes):
    result = TopTools_ListOfShape()
    for shape in shapes:
        result.Append(shape.wrapped)
    return result


def boolean_op(op, a, b, tol):
    require(op in OPERATIONS, "op must be add, cut or common")
    builder = OPERATIONS[op]()
    builder.SetRunParallel(False)
    builder.SetNonDestructive(True)
    builder.SetFuzzyValue(tol)
    builder.SetArguments(shape_list([a]))
    builder.SetTools(shape_list([b]))
    builder.Build()
    require(builder.IsDone(), f"OCCT {op} failed")
    return builder


def face_key(face):
    return (face.geomType(), *(round(v, 9) for v in face.Center().toTuple()), round(face.Area(), 9))


def face_names(shape, prefix, known=None, builder=None, generated=None):
    """Carry unchanged and Modified faces forward. Do not guess a split face by index."""
    faces = set(shape.Faces())
    tags = {k: v for k, v in (generated or {}).items() if v in faces}
    for label, old in (known or {}).items():
        descendants = {old} & faces
        if builder is not None:
            descendants.update(cq.Shape.cast(v) for v in builder.Modified(old.wrapped))
            if isinstance(builder, BRepOffsetAPI_DraftAngle):
                descendants.update(cq.Shape.cast(v) for v in builder.Generated(old.wrapped))
            descendants.intersection_update(faces)
        for i, face in enumerate(sorted(descendants, key=face_key), 1):
            if face not in tags.values():
                candidate = label if len(descendants) == 1 else f"{label}#{i}"
                if candidate not in tags:
                    tags[candidate] = face
    i = 1
    for face in sorted(faces - set(tags.values()), key=face_key):
        while f"{prefix}.face{i}" in tags:
            i += 1
        tags[f"{prefix}.face{i}"] = face
    require(len(tags) == len(faces), "ambiguous generated face names")
    return tags


def generated_faces(f, body, builder):
    """Use the source selection for new blend and offset faces when OCCT reports it."""
    if f["type"] == "shell":
        parents = [(f"inner.{key}", face) for key, face in body.faces.items()]
    elif f["type"] in ("fillet", "chamfer"):
        parents = [(f"face{i}", body.edge(pair)) for i, pair in enumerate(f["edges"], 1)]
    else:
        return {}
    result = {}
    for label, parent in parents:
        children = [cq.Shape.cast(s) for s in builder.Generated(parent.wrapped) if s.ShapeType() == TopAbs_FACE]
        if len(children) == 1 and children[0] not in result.values():
            result[f"{f['id']}.{label}"] = children[0]
    return result


@dataclass
class Part:
    shape: cq.Solid
    faces: dict
    volume: float
    density: float | None = None

    def face(self, label):
        require(label in self.faces, f"missing or split face {label!r}, inspect the previous feature")
        return self.faces[label]

    def edge(self, selector):
        a, b = array(selector, "edge (two adjacent face IDs)", 2, 2)
        matches = set(self.face(a).Edges()) & set(self.face(b).Edges())
        require(a != b and len(matches) == 1, f"edge between {a} and {b} must be unique")
        return matches.pop()


def swept(f, sketch, units):
    face, origins = sketch.profile()
    if f["type"] == "revolve":
        angle = number(f.get("angle", 360), "revolve degrees", 1e-6, 360)
        axis = gp_Ax1(gp_Pnt(*units.xyz(f.get("at", ORIGIN))), gp_Dir(*direction(f.get("axis", Z))))
        builder = BRepPrimAPI_MakeRevol(face.wrapped, axis, radians(angle), True)
    else:
        depth = units.length(f["depth"])
        require(abs(depth) > units.tol, "zero or sub-tolerance pad/cut depth")
        builder = BRepPrimAPI_MakePrism(face.wrapped, sketch.plane.zDir.multiply(depth).wrapped, True)
    require(builder.IsDone(), f"failed {f['type']}")
    shape = cq.Shape.cast(builder.Shape())
    known = {}
    for edge, key in origins.items():
        for surface in builder.Generated(edge.wrapped):
            if surface.ShapeType() == TopAbs_FACE:
                known[f"{f['id']}.side.{key}"] = cq.Shape.cast(surface)
    for label, cap in [("start", builder.FirstShape()), ("end", builder.LastShape())]:
        if not cap.IsNull() and cap.ShapeType() == TopAbs_FACE:
            known[f"{f['id']}.{label}"] = cq.Shape.cast(cap)
    return shape, face_names(shape, f["id"], known)


def thread(f, units):
    """Sweep a truncated V along a cylindrical helix, crossing the nominal radius."""
    r, pitch, height, depth = (units.size(f[k]) for k in ("radius", "pitch", "height", "depth"))
    require(depth < min(r, pitch) and height / pitch <= 32, "thread depth must be below radius and pitch, 32 turns max")
    at, axis = cq.Vector(units.xyz(f["at"])), cq.Vector(direction(f.get("axis", Z)))
    path = cq.Wire.makeHelix(pitch, height, r, at, axis, lefthand=boolean(f.get("left", False), "left"))
    radial = (path.startPoint() - at).normalized()
    root, crest = r - depth / 4, r + depth
    profile = cq.Wire.makePolygon([at + radial * radius + axis * (z * pitch)
                                   for radius, z in [(root, -.35), (crest, -.065),
                                                     (crest, .065), (root, .35)]], close=True)
    return cq.Solid.sweep(profile, [], path, True, True)


def stock(f, sketches, parts, units):
    kind, prefix = f["type"], f["id"]
    at = units.xyz(f.get("at", ORIGIN))
    axis = direction(f.get("axis", Z))
    known = {}
    if kind == "box":
        dims = [units.size(v) for v in array(f["size"], "box size", 3, 3)]
        shape = cq.Solid.makeBox(*dims, at)
        for face in shape.Faces():
            n = face.normalAt().toTuple()
            i = max(range(3), key=lambda j: abs(n[j]))
            known[f"{prefix}.{'xyz'[i]}{'max' if n[i] > 0 else 'min'}"] = face
    elif kind in ("cylinder", "hole"):
        shape = cq.Solid.makeCylinder(units.size(f["radius"]), units.size(f["depth"]), at, axis)
        for face in shape.Faces():
            role = "wall"
            if face.geomType() == "PLANE":
                role = "end" if face.normalAt().dot(cq.Vector(axis)) > 0 else "start"
            known[f"{prefix}.{role}"] = face
    elif kind == "sphere":
        shape = cq.Solid.makeSphere(units.size(f["radius"]), at, angleDegrees1=-90)
    elif kind == "thread":
        shape = thread(f, units)
    elif kind == "boolean":
        require(f["tool"] in parts, "boolean needs a previously defined tool part")
        tool = parts[f["tool"]]
        return tool.shape, {f"{prefix}.{k}": v for k, v in tool.faces.items()}
    else:
        require(f["sketch"] in sketches, f"unknown sketch {f['sketch']}")
        return swept(f, sketches[f["sketch"]], units)
    return shape, face_names(shape, prefix, known)


def modify(f, body, units):
    kind = f["type"]
    if kind in ("fillet", "chamfer"):
        edges = [body.edge(pair) for pair in array(f["edges"], "edges", 1, 64)]
        require(len(set(edges)) == len(edges), "repeated edge")
        if kind == "chamfer":
            builder = BRepFilletAPI_MakeChamfer(body.shape.wrapped)
            for edge in edges:
                builder.Add(units.size(f["distance"]), edge.wrapped)
        else:
            builder = BRepFilletAPI_MakeFillet(body.shape.wrapped)
            radius = f["radius"]
            radii = array(radius, "start and end radii", 2, 2) if isinstance(radius, list) else [radius]
            for edge in edges:
                builder.Add(*(units.size(r) for r in radii), edge.wrapped)
    elif kind == "nurbs":
        return BRepBuilderAPI_NurbsConvert(body.shape.wrapped, True)
    else:
        faces = [body.face(k) for k in array(f["faces"], "faces", 1, 64)]
        require(len(set(faces)) == len(faces), "repeated face")
        if kind == "shell":
            builder = BRepOffsetAPI_MakeThickSolid()
            builder.MakeThickSolidByJoin(body.shape.wrapped, shape_list(faces),
                                         -units.size(f["thickness"]), units.tol, Join=GeomAbs_Intersection)
            return builder
        builder = BRepOffsetAPI_DraftAngle(body.shape.wrapped)
        pull = gp_Dir(*direction(f["axis"]))
        neutral = gp_Pln(gp_Pnt(*units.xyz(f["at"])), pull)
        angle = number(f["angle"], "draft degrees", -85, 85)
        require(abs(angle) > 1e-6, "zero draft angle")
        for face in faces:
            builder.Add(face.wrapped, pull, radians(angle), neutral)
            require(builder.AddDone(), "cannot draft selected face about neutral plane")
    builder.Build()
    return builder


SIGNATURES = {
    "box": ("size", "at op"), "cylinder": ("radius depth", "at axis op"),
    "sphere": ("radius", "at op"), "pad": ("sketch depth", "op"),
    "revolve": ("sketch", "axis at angle op"), "cut": ("sketch depth", ""),
    "hole": ("at radius depth", "axis"), "boolean": ("tool op", ""),
    "thread": ("at radius pitch height depth", "axis left internal"),
    "fillet": ("edges radius", ""), "chamfer": ("edges distance", ""),
    "shell": ("faces thickness", ""), "draft": ("faces angle axis at", ""), "nurbs": ("", ""),
}
MODIFIERS = {"fillet", "chamfer", "shell", "draft", "nurbs"}


def apply(f, body, sketches, parts, units):
    kind, prefix = f["type"], f["id"]
    if kind in MODIFIERS:
        require(body is not None, f"{kind} needs existing stock")
        builder = modify(f, body, units)
        require(builder.IsDone(), f"impossible {kind}, check selection and dimensions")
        solid, volume = validate(cq.Shape.cast(builder.Shape()), units.tol)
        tags = face_names(solid, prefix, body.faces, builder, generated_faces(f, body, builder))
        if kind == "shell":
            require(volume < body.volume, "inverted or impossible shell")
    else:
        op = f.get("op", "add")
        if kind in ("cut", "hole") or boolean(f.get("internal", False), "internal"):
            op = "cut"
        tool, tags = stock(f, sketches, parts, units)
        solid, volume = validate(tool, units.tol)
        if body is None:
            require(op == "add" and kind not in ("boolean", "thread"), f"{kind} needs existing stock")
        else:
            builder = boolean_op(op, body.shape, solid, units.tol)
            solid, volume = validate(cq.Shape.cast(builder.Shape()), units.tol)
            delta = volume - body.volume
            eps = max(units.tol**3, body.volume * 1e-12)
            require(op == "common" or (delta if op == "add" else -delta) > eps,
                    f"{op} removed or added no material")
            tags = face_names(solid, prefix, {**body.faces, **tags}, builder)
    return Part(solid, tags, volume)


def replay(doc, sketches, units, suppress=()):
    parts, history = {}, {}
    pending = set(suppress)
    for key, spec in table(doc.get("parts", {}), "parts", 32).items():
        fields(spec, "features density_kg_m3", "features")
        body = None
        history[key] = []
        seen = set()
        for f in array(spec["features"], "features", 1, 64):
            fid = name(f["id"])
            require(fid not in seen, f"duplicate feature {key}.{fid}")
            seen.add(fid)
            try:
                kind = f["type"]
                require(kind in SIGNATURES, f"unsupported feature {kind}")
                required, optional = SIGNATURES[kind]
                fields(f, f"id type suppressed {required} {optional}", required)
                record = {"id": fid, "type": kind}
                for source in ("edges", "faces", "sketch", "tool"):
                    if source in f:
                        record[source] = f[source]
                history[key].append(record)
                if boolean(f.get("suppressed", False), "suppressed") or f"{key}.{fid}" in pending:
                    pending.discard(f"{key}.{fid}")
                    record["suppressed"] = True
                    continue
                candidate = apply(f, body, sketches, parts, units)
                old = body.faces if body else {}
                record.update(added=sorted(candidate.faces.keys() - old.keys()),
                              removed=sorted(old.keys() - candidate.faces.keys()),
                              modified=sorted(k for k in old.keys() & candidate.faces.keys()
                                              if old[k] != candidate.faces[k]), volume_mm3=candidate.volume)
                body = candidate
            except Exception as exc:
                last = None if body is None else {"volume_mm3": body.volume, "faces": sorted(body.faces),
                                                 "bounds_mm": bounds(body.shape)}
                raise Rejected(f"{key}.{fid} failed: {exc}", failed_feature=f"{key}.{fid}",
                               last_valid=last) from exc
        require(body is not None, f"no active stock in {key}")
        if "density_kg_m3" in spec:
            body.density = number(spec["density_kg_m3"], "density_kg_m3", 1e-12, 1e6)
        parts[key] = body
    require(not pending, f"unknown suppression {sorted(pending)}")
    require(parts, "build needs at least one part")
    return parts, history
