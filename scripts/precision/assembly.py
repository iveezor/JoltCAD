"""Hierarchical, instanced XDE STEP exchange. Local solid definitions stay in millimetres."""
import re
from dataclasses import dataclass, field

import cadquery as cq
import numpy as np
from OCP.IFSelect import IFSelect_RetDone
from OCP.Interface import Interface_Static
from OCP.STEPCAFControl import STEPCAFControl_Reader, STEPCAFControl_Writer
from OCP.TCollection import TCollection_AsciiString, TCollection_ExtendedString
from OCP.TColStd import TColStd_SequenceOfAsciiString
from OCP.TDataStd import TDataStd_Name
from OCP.TDF import TDF_Label, TDF_LabelSequence, TDF_Tool
from OCP.TDocStd import TDocStd_Document
from OCP.XCAFDoc import XCAFDoc_DocumentTool

from .common import MAX_INSTANCES, array, fields, name, number, require
from .kernel import ORIGIN, Part, bounds, face_names, validate


@dataclass
class Node:
    key: str
    part: str | None = None
    location: cq.Location = field(default_factory=cq.Location)
    children: list = field(default_factory=list)


@dataclass
class Instance:
    key: str
    part: str
    location: cq.Location
    body: Part

    def transform(self):
        t = self.location.wrapped.Transformation()
        return [[t.Value(i, j) for j in range(1, 5)] for i in range(1, 4)]


def layout(doc, parts, units):
    def group(items, depth):
        require(depth <= 8, "assembly deeper than eight levels")
        nodes, used = [], set()
        for spec in array(items, "assembly", 1, MAX_INSTANCES):
            fields(spec, "id part children at rotate", "id")
            key = name(spec["id"])
            require(key not in used, f"duplicate instance ID {key}")
            used.add(key)
            position = units.xyz(spec.get("at", ORIGIN))
            angles = tuple(number(v) for v in array(spec.get("rotate", ORIGIN), "rotate", 3, 3))
            require(("children" in spec) != ("part" in spec), "instance needs either part or children")
            node = Node(key, spec.get("part"), cq.Location(position, angles))
            if "children" in spec:
                node.children = group(spec["children"], depth + 1)
            else:
                require(node.part in parts, f"unknown assembly part {node.part}")
            nodes.append(node)
        return nodes

    defaults = [{"id": k, "part": k} for k in parts]
    return Node(doc["name"], children=group(doc.get("assembly", defaults), 1))


def instances(root, parts):
    out = {}

    def visit(node, path, loc):
        world = loc * node.location
        if node.children:
            for child in node.children:
                visit(child, path + [child.key], world)
        else:
            require(len(out) < MAX_INSTANCES, "too many assembly instances")
            local = parts[node.part]
            shape = local.shape.moved(world)
            require(max(map(abs, bounds(shape))) <= 1e6, "assembly placement outside +/-1 km modeling envelope")
            faces = {k: v.moved(world) for k, v in local.faces.items()}
            key = "/".join(path)
            out[key] = Instance(key, node.part, world, Part(shape, faces, local.volume, local.density))
    visit(root, [], cq.Location())
    return out


def document():
    doc = TDocStd_Document(TCollection_ExtendedString("XmlXCAF"))
    XCAFDoc_DocumentTool.SetLengthUnit_s(doc, .001)
    return doc, XCAFDoc_DocumentTool.ShapeTool_s(doc.Main())


def write_step(path, root, parts):
    doc, tool = document()
    definitions = {}

    def label(obj, key):
        TDataStd_Name.Set_s(obj, TCollection_ExtendedString(key))

    def add(node):
        if node.part in definitions:
            return definitions[node.part]
        result = tool.NewShape()
        if node.part:
            body = parts[node.part]
            tool.SetShape(result, body.shape.wrapped)
            label(result, node.part)
            for key, face in body.faces.items():
                sub = tool.AddSubShape(result, face.wrapped)
                require(not sub.IsNull(), f"cannot tag STEP face {key}")
                label(sub, key)
            definitions[node.part] = result
        else:
            label(result, node.key)
            for child in node.children:
                component = tool.AddComponent(result, add(child), child.location.wrapped)
                label(component, child.key)
        return result

    add(root)
    tool.UpdateAssemblies()
    writer = STEPCAFControl_Writer()
    writer.SetNameMode(True)
    Interface_Static.SetIVal_s("write.stepcaf.subshapes.name", 1)
    Interface_Static.SetCVal_s("xstep.cascade.unit", "MM")
    Interface_Static.SetCVal_s("write.step.unit", "MM")
    require(writer.Transfer(doc) and writer.Write(str(path)) == IFSelect_RetDone, "STEP writer failed")
    # OCCT inserts local wall time. Fix only the FILE_NAME timestamp for repeatable exports.
    payload = path.read_bytes()
    payload = re.sub(rb"(FILE_NAME\('[^']*',')[0-9T:-]+(')", rb"\g<1>2000-01-01T00:00:00\2",
                     payload, count=1)
    path.write_bytes(payload)


def label_name(label):
    attr = TDataStd_Name()
    if label.FindAttribute(TDataStd_Name.GetID_s(), attr):
        return attr.Get().ToExtString()
    return ""


def safe_id(raw, used):
    base = re.sub("[^a-zA-Z0-9_-]+", "_", raw).strip("_") or "Part"
    if not base[0].isalpha():
        base = "P_" + base
    key = base[:48]
    i = 2
    while key in used:
        key = f"{base[:42]}_{i}"
        i += 1
    used.add(key)
    return key


def read_step(path, units):
    require(path.stat().st_size <= 32 * 1024**2, "STEP exceeds 32 MiB")
    data = path.read_bytes().upper()
    require(data.lstrip().startswith(b"ISO-10303-21;"), "expected a STEP Part 21 file")
    require(not any(token in data for token in (b"DOCUMENT_FILE", b"EXTERNAL_SOURCE",
                                                b"DOCUMENT_REFERENCE", b"REFERENCE;", b"ANCHOR;")),
            "external STEP references are unsupported")
    reader = STEPCAFControl_Reader()
    reader.SetNameMode(True)
    Interface_Static.SetIVal_s("read.stepcaf.subshapes.name", 1)
    Interface_Static.SetCVal_s("xstep.cascade.unit", "MM")
    require(reader.ReadFile(str(path)) == IFSelect_RetDone, "cannot read STEP file")
    length = TColStd_SequenceOfAsciiString()
    reader.Reader().FileUnits(length, TColStd_SequenceOfAsciiString(), TColStd_SequenceOfAsciiString())
    source_units = [v.ToCString() for v in length]
    require(source_units, "STEP must declare length units")
    doc, tool = document()
    require(reader.Transfer(doc), "cannot transfer STEP B-rep")
    roots = TDF_LabelSequence()
    tool.GetFreeShapes(roots)
    require(roots.Length() > 0, "STEP contains no roots")
    definitions, parts, used_parts = {}, {}, set()
    count = 0

    def visit(label, used, depth):
        nonlocal count
        count += 1
        require(depth <= 8 and count <= MAX_INSTANCES * 8 + 1, "STEP assembly exceeds traversal limits")
        ref, occurrence, loc = label, "", cq.Location()
        if tool.IsReference_s(label):
            ref = TDF_Label()
            require(tool.GetReferredShape_s(label, ref), "broken STEP reference")
            occurrence = label_name(label)
            loc = cq.Location(tool.GetLocation_s(label))
        definition = label_name(ref)
        raw = occurrence if occurrence and not occurrence.isdigit() else definition
        node = Node(safe_id(raw, used), location=loc)
        if tool.IsAssembly_s(ref):
            children = TDF_LabelSequence()
            tool.GetComponents_s(ref, children)
            ids = set()
            node.children = [visit(child, ids, depth + 1) for child in children]
            require(node.children, "empty STEP assembly")
        else:
            entry = TCollection_AsciiString()
            TDF_Tool.Entry_s(ref, entry)
            token = entry.ToCString()
            if token not in definitions:
                require(len(parts) < MAX_INSTANCES, "too many STEP definitions")
                ident = safe_id(definition, used_parts)
                solid, volume = validate(cq.Shape.cast(tool.GetShape_s(ref)), units.tol)
                labels = TDF_LabelSequence()
                tool.GetSubShapes_s(ref, labels)
                named = {}
                for sub in labels:
                    tag = label_name(sub)
                    if re.fullmatch(r"[A-Za-z][A-Za-z0-9_.#-]{0,4095}", tag) and tag not in named:
                        named[tag] = cq.Shape.cast(tool.GetShape_s(sub))
                parts[ident] = Part(solid, face_names(solid, "step", named), volume)
                definitions[token] = ident
            node.part = definitions[token]
        return node

    ids = set()
    nodes = [visit(root, ids, 0) for root in roots]
    root = nodes[0] if len(nodes) == 1 and nodes[0].children else Node("Imported", children=nodes)
    return root, parts, source_units


def surface_gap(a, b):
    """Sample vertices, edge midpoints and face interiors against the actual trimmed boundary."""
    from .measure import surface_samples

    target = cq.Compound.makeCompound(b.Shells())
    edges = a.Edges()
    points = [e.positionAt(t) for e in edges[::max(1, len(edges) // 24)] for t in (0, .5)]
    faces = a.Faces()
    for face in faces[::max(1, len(faces) // 24)]:
        sample = next(surface_samples(face, 1e-7, 3), None)
        if sample:
            points.append(sample[1])
    return max((target.distance(cq.Vertex.makeVertex(*p.toTuple())) for p in points), default=0.)


def round_trip(path, root, original, units):
    other_root, parts, step_units = read_step(path, units)
    loaded = instances(other_root, parts)
    require(step_units == ["millimetre"], f"unexpected export units {step_units}")
    require(root.key == other_root.key and original.keys() == loaded.keys(), "STEP hierarchy changed")
    checks = {}
    for key, inst in original.items():
        other = loaded[key]
        require(other.part == inst.part, f"STEP lost definition for {key}")
        a, b = inst.body, other.body
        require(a.faces.keys() == b.faces.keys(), f"STEP lost face identifiers for {key}")
        pose = np.abs(np.array(inst.transform()) - np.array(other.transform()))
        delta = abs(a.volume - b.volume)
        box = float(max(abs(u - v) for u, v in zip(bounds(a.shape), bounds(b.shape))))
        gap = max(surface_gap(a.shape, b.shape), surface_gap(b.shape, a.shape))
        require(box <= units.tol and gap <= units.tol and pose[:, :3].max() <= 1e-8
                and pose[:, 3].max() <= units.tol and delta <= units.tol * a.shape.Area(),
                f"STEP deviation exceeds tolerance on {key} (box {box:g}, samples {gap:g}, volume {delta:g})")
        checks[key] = {"bounds_delta_mm": box, "sampled_surface_gap_mm": gap, "volume_delta_mm3": delta}
    return {"units": step_units, "hierarchy_verified": True, "face_ids_verified": True, "instances": checks}
