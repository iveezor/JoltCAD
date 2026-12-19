"""A3 third-angle orthographic sheet with true OCCT hidden-line removal and a CSV BOM."""
import csv
import math
from xml.sax.saxutils import escape

import cadquery as cq
import numpy as np
from OCP.BRepAdaptor import BRepAdaptor_Surface
from OCP.BRepLib import BRepLib
from OCP.gp import gp_Ax2, gp_Dir, gp_Pnt
from OCP.HLRAlgo import HLRAlgo_Projector
from OCP.HLRBRep import HLRBRep_Algo, HLRBRep_HLRToShape

from .common import require
from .kernel import bounds


def bom(path, instances):
    groups = {}
    for key, inst in instances.items():
        groups.setdefault(inst.part, []).append(key)
    rows = []
    with path.open("x", encoding="utf-8", newline="") as stream:
        writer = csv.writer(stream)
        writer.writerow(["item", "part", "quantity", "each_mm3", "density_kg_m3", "each_kg", "paths"])
        for i, (part, keys) in enumerate(sorted(groups.items()), 1):
            body = instances[keys[0]].body
            mass = body.density * body.volume * 1e-9 if body.density else None
            rows.append((i, part, len(keys), body.volume))
            writer.writerow([*rows[-1], body.density, mass, "|".join(keys)])
    return rows


def projected(shape, center, direction, horizontal, scale):
    frame = gp_Ax2(gp_Pnt(*center), gp_Dir(*direction), gp_Dir(*horizontal))
    algo = HLRBRep_Algo()
    algo.Add(shape.wrapped)
    algo.Projector(HLRAlgo_Projector(frame))
    algo.Update()
    algo.Hide()
    lines = HLRBRep_HLRToShape(algo)
    paths = []
    total = 0
    for style, groups in [("hidden", [lines.HCompound(), lines.OutLineHCompound()]),
                          ("visible", [lines.VCompound(), lines.Rg1LineVCompound(), lines.OutLineVCompound()])]:
        for compound in groups:
            if compound.IsNull():
                continue
            BRepLib.BuildCurves3d_s(compound, 1e-7)
            for edge in cq.Shape.cast(compound).Edges():
                points, _ = edge.sample(float(.025 / scale))
                total += len(points)
                require(total <= 250_000, "drawing view exceeds 250000 points")
                if len(points) > 1:
                    d = "M" + "L".join(f"{p.x*scale:.4f},{-p.y*scale:.4f}" for p in points)
                    paths.append(f'<path class="{style}" d="{d}{"Z" if edge.IsClosed() else ""}"/>')
    require(paths, "empty hidden-line projection")
    return paths


def dimension(span, offset, value, vertical=False):
    # Place witness lines just clear of the outlines, with the text above the dimension line.
    a, b, y = -span / 2, span / 2, -offset / 2 - 9
    tip = min(2.6, span / 4)
    return (f'<g class="dim" transform="rotate({-90 if vertical else 0})">'
            f'<path d="M{a},{y-2}v10 M{b},{y-2}v10 M{a},{y}H{b}"/>'
            f'<path class="arrow" d="M{a},{y}l{tip},-.52v1.04Z M{b},{y}l{-tip},-.52v1.04Z"/>'
            f'<text x="0" y="{y-1.7}" text-anchor="middle">{value:.7g}</text></g>')


def vertical_bores(instances):
    """Only dimension complete inward cylindrical bands. Do not infer thread or hole standards."""
    rows = []
    for inst in instances.values():
        for face in inst.body.faces.values():
            if face.geomType() != "CYLINDER":
                continue
            cyl = BRepAdaptor_Surface(face.wrapped).Cylinder()
            if abs(cyl.Axis().Direction().Z()) < 1 - 1e-12:
                continue
            a, b, c, d = face.uvBounds()
            radius = cyl.Radius()
            if not math.isclose(face.Area(), math.tau * radius * (d - c), rel_tol=1e-8):
                continue
            n, p = face.normalAt((a+b)/2, (c+d)/2)
            center = cq.Vector(cyl.Location())
            if n.dot(p - center) < 0:
                rows.append((center.x, center.y, 2 * radius, d - c))
    return sorted(rows)


def sheet(path, title, instances, rows, digest):
    compound = cq.Compound.makeCompound([inst.body.shape for inst in instances.values()])
    bbox = np.array(bounds(compound)).reshape(2, 3)
    x, y, z = bbox[1] - bbox[0]
    scale = min(154 / x, 88 / y, 80 / z)
    bores = vertical_bores(instances)
    svg = ['<svg xmlns="http://www.w3.org/2000/svg" width="420mm" height="297mm" viewBox="0 0 420 297">',
           f'<title>{escape(title)} · dimensioned orthographic views</title>',
           '''<style>
           text{font-family:"DejaVu Sans",sans-serif;font-size:3.5px;fill:#172230}
           .heading{font-weight:700;font-size:4.7px}.small{font-size:3px;letter-spacing:.22px}
           .rule,.visible,.hidden,.dim path{fill:none;stroke:#172230;stroke-width:.38;stroke-linejoin:round}
           .rule{stroke-width:.24}.hidden{stroke:#71808d;stroke-width:.21;stroke-dasharray:2 1.1}
           .dim path{stroke:#164d9f;stroke-width:.19}.dim text,.dim path.arrow{fill:#164d9f}
           </style>
           <rect width="420" height="297" fill="#fff"/>
           <path class="rule" d="M9 9H411V288H9Z M9 251H411 M212 9V251 M212 135H411 M9 135H212"/>
           <text x="15" y="17" class="small">01   TOP    /    XY</text>
           <text x="15" y="143" class="small">02   FRONT    /    XZ</text>
           <text x="218" y="143" class="small">03   RIGHT    /    YZ</text>''']
    for label, cx, cy, view, h, w, ht in [
            ("top", 116, 77, (0, 0, 1), (1, 0, 0), x, y),
            ("front", 116, 199, (0, -1, 0), (1, 0, 0), x, z),
            ("right", 317, 199, (1, 0, 0), (0, 1, 0), y, z)]:
        svg.append(f'<g id="{label}" transform="translate({cx} {cy})">')
        svg.extend(projected(compound, bbox.mean(axis=0), view, h, scale))
        if label == "top":
            for px, py, diameter, _ in bores:
                u, v = (np.array([px, py]) - bbox.mean(axis=0)[:2]) * [scale, -scale]
                r = min(3, diameter * scale * .25)
                svg.append(f'<path stroke="#164d9f" stroke-width=".17" d="M{u-r},{v}h{2*r} M{u},{v-r}v{2*r}"/>')
        svg.append(dimension(w * scale, ht * scale, w))
        svg.append(dimension(ht * scale, w * scale, ht, True))
        svg.append('</g>')
    svg += ['''<text x="220" y="22" class="heading">Bill of materials</text>
            <path class="rule" d="M220 27H403 M220 37H403"/>
            <g class="small"><text x="220" y="34">ITEM</text><text x="238" y="34">PART</text>
            <text x="341" y="34">QTY</text><text x="403" y="34" text-anchor="end">EACH · mm³</text></g>''']
    for i, part, count, volume in rows[:8]:
        svg.append(f'<g transform="translate(0 {34+i*9})"><text x="220">{i:02}</text>'
                   f'<text x="238">{escape(part[:30])}{"…" if len(part)>30 else ""}</text>'
                   f'<text x="341">{count}</text><text x="403" text-anchor="end">{volume:.7g}</text></g>')
    if bores and len(rows) <= 5:
        top = 47 + 9 * len(rows)
        shown = bores[:(110 - top - 8) // 8]
        svg.append(f'<g id="bores" transform="translate(0 {top})"><text x="220" class="heading">'
                   f'Vertical bores · {len(shown)} of {len(bores)}</text>')
        for x0, field in zip((220, 267, 314, 361), ("WORLD X", "WORLD Y", "DIAMETER", "WALL LENGTH")):
            svg.append(f'<text x="{x0}" y="8" class="small">{field}</text>')
        for i, bore in enumerate(shown, 2):
            for x0, value in zip((220, 267, 314, 361), bore):
                svg.append(f'<text x="{x0}" y="{8*i}">{value:.7g}</text>')
        svg.append('</g>')
    svg.append(f'''<path class="rule" d="M220 112H403 M212 251V288 M309 251V288 M369 251V288"/>
        <text x="220" y="121" class="small">{len(rows)} DEFINITIONS   /   {len(instances)} INSTANCES   /   FULL LIST IN bom.csv</text>
        <text x="220" y="129">Dimensions show the assembly envelope. Dashed lines indicate hidden edges.</text>
        <text x="16" y="261" class="small">JOLTCAD     /     PRECISION</text>
        <text x="16" y="272" class="heading">{escape(title)}</text>
        <text x="16" y="282">Geometry review only. Verify fit and tolerances before manufacture.</text>
        <text x="219" y="261" class="small">PROJECTION</text><text x="219" y="272">Third angle   /   Z up</text>
        <text x="219" y="282">Source   {digest[:16]}</text>
        <text x="316" y="261" class="small">SCALE</text><text x="316" y="272">{scale:.6g} : 1</text>
        <text x="316" y="282">Units   mm</text>
        <text x="376" y="261" class="small">SHEET</text><text x="376" y="272">A3</text>
        <text x="376" y="282">1 / 1</text></svg>''')
    path.write_text("\n".join(svg), encoding="utf-8", newline="\n")
