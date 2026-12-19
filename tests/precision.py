"""Real OCCT, mesh, slicer and process tests. Run with the interpreter in docs/precision.md."""
import copy
import csv
import hashlib
import json
import math
import os
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path
from xml.etree import ElementTree

ROOT = Path(__file__).resolve().parents[1]
SCRIPTS = ROOT / "scripts"
CLI = SCRIPTS / "precision.py"
ENGINE = ROOT / "target" / "release" / ("joltcad.exe" if os.name == "nt" else "joltcad")
SLICER = os.environ.get("JOLTCAD_PRUSA_SLICER")
sys.path.insert(0, str(SCRIPTS))

import cadquery as cq
import numpy as np
import trimesh
from OCP.IFSelect import IFSelect_RetDone
from OCP.STEPControl import STEPControl_Reader
from precision import assembly, drawing, kernel, measure, mesh, printable, sketch
from precision.common import Rejected, Units, design
from precision.example import LINK

MM = Units("mm", 1e-4)
Z = [0, 0, 1]
BASE = {"id": "base", "type": "box", "size": [20, 16, 10]}
EDGE = [["base.xmax", "base.zmax"]]


def build(features, *, sketches=None, units=MM, density=2700, suppress=()):
    parts, history = kernel.replay({"parts": {"p": {"features": features, "density_kg_m3": density}}},
                                   sketches or {}, units, suppress)
    return parts["p"], history["p"]


def rectangle(points, plane=None):
    data = {"points": dict(zip("abcd", points)), "plane": plane or {},
            "curves": {x: ["line", x, y] for x, y in zip("abcd", "bcda")}, "loops": [list("abcd")]}
    s = sketch.Sketch(data, MM)
    s.solve()
    return s


class Files(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix="JoltCAD precision test ")
        self.addCleanup(temp.cleanup)
        self.base = Path(temp.name)
        self.source = self.base / "link design.json"
        self.source.write_text(json.dumps(LINK), encoding="utf-8")

    def run_cli(self, *args, success=True):
        proc = subprocess.run([sys.executable, "-I", str(CLI), *map(str, args)],
                              cwd=self.base, capture_output=True, text=True, timeout=205, check=False)
        self.assertEqual(proc.returncode, 0 if success else 2, (proc.stdout, proc.stderr))
        self.assertEqual(proc.stderr if success else proc.stdout, "")
        data = json.loads(proc.stdout if success else proc.stderr)
        self.assertIs(data["ok"], success)
        return data


class Exact(Files):
    def test_D01_double_precision_across_scales_and_units(self):
        for unit, radius, height, factor in [("mm", .04, .12, 1), ("mm", 6.25, 9.5, 1),
                                              ("cm", 2.75, 3, 10), ("in", .5, 2, 25.4),
                                              ("m", 2, 5, 1000)]:
            with self.subTest(unit=unit, radius=radius):
                u = Units(unit, 1e-6)
                part, _ = build([{"id": "stock", "type": "cylinder", "radius": radius, "depth": height}], units=u)
                props = measure.properties(part, u.tol)
                r, h = radius * factor, height * factor
                np.testing.assert_allclose(props["size_mm"], [2*r, 2*r, h], rtol=1e-11)
                self.assertAlmostEqual(props["faces"]["stock.wall"]["radius_mm"], r)
                self.assertAlmostEqual(props["volume_mm3"] / (math.pi * r*r * h), 1, places=10)
                self.assertAlmostEqual(props["area_mm2"] / (2 * math.pi * r * (r + h)), 1, places=10)
                self.assertAlmostEqual(measure.analytic_wall(part), min(h, 2*r))
                root = assembly.Node("Fixture", children=[assembly.Node("shaft", "stock")])
                path = self.base / f"{unit}_{radius}.step"
                assembly.write_step(path, root, {"stock": part})
                check = assembly.round_trip(path, root, assembly.instances(root, {"stock": part}), u)
                self.assertLess(check["instances"]["shaft"]["sampled_surface_gap_mm"], 1e-7)

    def test_D01_exact_nurbs_and_tolerance_boundaries(self):
        part, _ = build([{"id": "stock", "type": "cylinder", "radius": 5, "depth": 8},
                         {"id": "rational", "type": "nurbs"}])
        info = measure.properties(part, MM.tol)
        self.assertTrue(info["faces"]["stock.wall"]["rational"])
        self.assertEqual(info["faces"]["stock.wall"]["type"], "BSPLINE")
        self.assertAlmostEqual(info["volume_mm3"], 200 * math.pi, delta=1e-5)
        source = self.base / "nurbs.step"
        root = assembly.Node("root", children=[assembly.Node("p", "p")])
        assembly.write_step(source, root, {"p": part})
        self.assertIn(b"RATIONAL_B_SPLINE_SURFACE", source.read_bytes())
        assembly.round_trip(source, root, assembly.instances(root, {"p": part}), MM)
        with self.assertRaises(Rejected):
            Units("mm", 1e-10)
        with self.assertRaises(Rejected):
            build([dict(BASE, size=[2, 3, MM.tol])])

    def test_D02_dof_changes_conflicts_and_redundancy(self):
        data = {"points": {"a": [0, 0], "b": [10, 1]}, "curves": {"line": ["line", "a", "b"]},
                "constraints": {"length": ["distance", "a", "b", 12]}}
        self.assertEqual(sketch.Sketch(data, MM).solve()["dof"], 3)
        data["constraints"].update(anchor=["fix", "a"], horizontal=["horizontal", "line"],
                                   redundant=["y", "b", 0])
        solved = sketch.Sketch(data, MM).solve()
        self.assertEqual((solved["dof"], solved["equations"]), (0, 5))
        np.testing.assert_allclose(solved["points_mm"]["b"], [12, 0], atol=1e-9)
        data["constraints"]["wrong"] = ["distance", "a", "b", 13]
        with self.assertRaises(Rejected) as caught:
            sketch.Sketch(data, MM).solve()
        self.assertEqual(set(caught.exception.details["conflicts"]), {"length", "wrong"})
        self.assertGreater(caught.exception.details["max_residual_mm"], .49)

    def test_D02_parallel_perpendicular_symmetry_and_coincidence(self):
        data = {"points": {"a": [3, 2], "b": [-2, 5], "o": [0, 0], "p": [0, 10],
                           "d": [1, 0], "t": [8, 2], "q": [1, 2]},
                "curves": {"axis": ["line", "o", "p"], "line": ["line", "o", "d"],
                           "base": ["line", "a", "t"]},
                "constraints": {"o": ["fix", "o"], "p": ["fix", "p"], "a": ["fix", "a"],
                                "d": ["fix", "d"], "sym": ["symmetry", "a", "b", "axis"],
                                "perp": ["perpendicular", "base", "axis"], "par": ["parallel", "base", "line"],
                                "length": ["distance", "a", "t", 6], "join": ["coincident", "q", "t"]}}
        result = sketch.Sketch(data, MM).solve()
        self.assertEqual(result["dof"], 0)
        np.testing.assert_allclose(result["points_mm"]["b"], [-3, 2], atol=1e-8)
        np.testing.assert_allclose(result["points_mm"]["q"], [9, 2], atol=1e-8)

    def test_D02_arc_tangency_dimension_rebuild_and_holes(self):
        for pitch, outer, hole in [(32, 8, 3), (44, 10, 4)]:
            doc, u = design(self.source, [f"pitch={pitch}", f"outer={outer}", f"bore={hole}"])
            sketches, reports = sketch.solve(doc, u)
            solved = reports["outline"]
            self.assertEqual(solved["dof"], 0)
            np.testing.assert_allclose(solved["points_mm"]["b"], [pitch, -outer], atol=1e-8)
            profile, origins = sketches["outline"].profile()
            self.assertEqual(set(origins.values()), set(doc["sketches"]["outline"]["curves"]))
            self.assertEqual(len(profile.Wires()), 3)
            expected = 2 * outer * pitch + math.pi * (outer**2 - 2 * hole**2)
            self.assertAlmostEqual(kernel.area(profile), expected, places=7)
            part = kernel.replay(doc, sketches, u, ["Link.deburr"])[0]["Link"]
            self.assertAlmostEqual(part.volume, 6 * expected, places=7)
            self.assertIn("web.side.leftEye", part.faces)
        with self.assertRaisesRegex(Rejected, "parallel"):
            sketch.plane_of({"normal": [1, 0, 0]}, MM)

    def test_D02_tangent_circles_and_invalid_sketch(self):
        data = {"points": {"a": [0, 0], "b": [4, 0]},
                "curves": {"big": ["circle", "a", 3], "small": ["circle", "b", 2]},
                "constraints": {"a": ["fix", "a"], "level": ["y", "b", 0], "r": ["radius", "big", 5],
                                "s": ["radius", "small", 2], "touch": ["tangent", "big", "small"]}}
        for mode, expected in (("internal", 3), ("external", 7)):
            data["constraints"]["touch"] = ["tangent", "big", "small", mode]
            solved = sketch.Sketch(data, MM).solve()
            self.assertAlmostEqual(solved["points_mm"]["b"][0], expected)
        crossed = rectangle([[0, 0], [2, 2], [0, 2], [2, 0]])
        with self.assertRaises(Rejected):
            build([{"type": "pad", "id": "stock", "sketch": "bad", "depth": 4}], sketches={"bad": crossed})

    def test_D03_revolve_pad_cut_and_geometry_provenance(self):
        profile = rectangle([[4, 0], [7, 0], [7, 10], [4, 10]], {"normal": [0, -1, 0]})
        for angle in (180, 360):
            turned, _ = build([{"type": "revolve", "id": "ring", "sketch": "p", "angle": angle}],
                              sketches={"p": profile})
            self.assertAlmostEqual(turned.volume, math.pi * 330 * angle / 360, places=7)
            self.assertIn("ring.side.b", turned.faces)
        cut = rectangle([[2, 2], [8, 2], [8, 8], [2, 8]], {"origin": [0, 0, 10]})
        part, log = build([BASE, {"type": "cut", "id": "pocket", "sketch": "p", "depth": -3}], sketches={"p": cut})
        self.assertAlmostEqual(part.volume, 3200 - 36 * 3)
        self.assertIn("pocket.end", part.faces)
        self.assertIn("base.zmax", log[-1]["modified"])
        self.assertEqual(part.faces["base.zmin"].geomType(), "PLANE")

    def test_D03_booleans_preserve_tool(self):
        for op, volume in (("cut", 1600), ("common", 1600), ("add", 4800)):
            doc = {"parts": {"tool": {"features": [dict(BASE, at=[10, 0, 0])]},
                             "main": {"features": [BASE, {"id": "set", "type": "boolean", "tool": "tool", "op": op}]}}}
            parts, _ = kernel.replay(doc, {}, MM)
            self.assertAlmostEqual(parts["tool"].volume, 3200)
            self.assertAlmostEqual(parts["main"].volume, volume)

    def test_D03_fillets_chamfer_shell_and_draft(self):
        constant, _ = build([BASE, {"id": "round", "type": "fillet", "edges": EDGE, "radius": 2}])
        self.assertAlmostEqual(constant.volume, 3200 - 16 * (4 - math.pi), places=7)
        self.assertAlmostEqual(measure.face_info(constant.faces["round.face1"])["radius_mm"], 2)
        variable, _ = build([BASE, {"id": "blend", "type": "fillet", "edges": EDGE, "radius": [1, 3]}])
        self.assertLess(variable.volume, constant.volume)
        self.assertEqual(variable.faces["blend.face1"].geomType(), "BSPLINE")
        edges = variable.faces["blend.face1"].Edges()
        # OCCT represents these quarter circles as B-splines, so derive the
        # two radii independently from the end lengths on the Y-normal planes.
        end_radii = sorted(2 * e.Length() / math.pi for e in edges
                           if abs(e.startPoint().y - e.endPoint().y) < 1e-7)
        np.testing.assert_allclose(end_radii, [1, 3], atol=1e-5)
        bevel, _ = build([BASE, {"id": "edge", "type": "chamfer", "edges": EDGE, "distance": 2}])
        self.assertAlmostEqual(bevel.volume, 3200 - 16 * 2)
        cup, _ = build([BASE, {"id": "thin", "type": "shell", "faces": ["base.zmax"], "thickness": 1}])
        self.assertAlmostEqual(cup.volume, 3200 - 18 * 14 * 9)
        self.assertIn("thin.inner.base.xmin", cup.faces)
        self.assertAlmostEqual(measure.wall(cup, MM.tol, 3)["minimum_observed_mm"], 1)
        taper, _ = build([BASE, {"id": "taper", "type": "draft", "faces": ["base.xmax"],
                                     "angle": 4, "axis": Z, "at": [0, 0, 0]}])
        self.assertAlmostEqual(taper.volume, 3200 - 800 * math.tan(math.radians(4)), places=7)
        self.assertAlmostEqual(measure.draft(taper, Z, MM.tol, 3, ["base.xmax"])["faces"]["base.xmax"]["min_deg"], 4)

    def test_D03_thread_solid_and_STEP(self):
        for internal in [False, True]:
            with self.subTest(internal=internal):
                features = [{"id": "stock", "type": "cylinder", "radius": 7 if internal else 5, "depth": 7}]
                if internal:
                    features.append({"id": "bore", "type": "hole", "radius": 5, "at": [0, 0, 0], "depth": 7})
                features.append({"id": "rib", "type": "thread", "radius": 5, "at": [0, 0, 1], "pitch": 1.5,
                                     "height": 4.5, "depth": .55, "left": internal, "internal": internal})
                part, log = build(features)
                self.assertGreater((part.volume - log[-2]["volume_mm3"]) * (-1 if internal else 1), 25)
                self.assertTrue(any(f.geomType() == "BSPLINE" for f in part.faces.values()))
                self.assertLess(measure.signed_distance(part, [5.2, 0, 2.5], MM.tol)["signed_distance_mm"]
                                * (-1 if internal else 1), 0)
                path = self.base / f"thread{internal}.step"
                node = assembly.Node("Root", children=[assembly.Node("item", "bolt")])
                assembly.write_step(path, node, {"bolt": part})
                check = assembly.round_trip(path, node, assembly.instances(node, {"bolt": part}), MM)
                self.assertLess(check["instances"]["item"]["sampled_surface_gap_mm"], 1e-7)

    def test_D03_invalid_feature_keeps_last_valid_body(self):
        for bad in [{"type": "fillet", "id": "bad", "radius": 30, "edges": EDGE},
                    {"type": "hole", "id": "bad", "at": [5, 6, 0], "radius": 5, "depth": 10},
                    {"type": "hole", "id": "bad", "at": [50, 50, 0], "radius": 2, "depth": 10},
                    {"type": "shell", "id": "bad", "thickness": 12, "faces": ["base.zmax"]},
                    {"type": "box", "id": "bad", "at": [30, 0, 0], "size": [2, 2, 2]}]:
            with self.subTest(feature=bad), self.assertRaises(Rejected) as failed:
                build([BASE, bad])
            self.assertEqual(failed.exception.details["failed_feature"], "p.bad")
            self.assertAlmostEqual(failed.exception.details["last_valid"]["volume_mm3"], 3200)
            recovered, history = build([BASE, bad], suppress=["p.bad"])
            self.assertAlmostEqual(recovered.volume, 3200)
            self.assertTrue(history[-1]["suppressed"])


class AnalysisAndExchange(Files):
    def test_D04_mass_cog_inertia_section_wall_and_signed_distance(self):
        body, _ = build([BASE], density=7800)
        info = measure.properties(body, MM.tol)
        expected_mass = 3200 * 7800 * 1e-9
        self.assertAlmostEqual(info["mass_kg"], expected_mass)
        np.testing.assert_allclose(info["center_of_gravity_mm"], [10, 8, 5])
        self.assertAlmostEqual(info["inertia_at_cog_kg_m2"][0][0], expected_mass * (16**2 + 10**2) * 1e-6 / 12, places=13)
        self.assertAlmostEqual(measure.wall(body, MM.tol, 3)["minimum_observed_mm"], 10)
        self.assertAlmostEqual(measure.analytic_wall(body), 10)
        cut = measure.section(body, [10, 8, 5], [1, 0, 1], MM.tol)
        self.assertAlmostEqual(cut["area_mm2"], 16 * math.sqrt(200))
        self.assertAlmostEqual(cut["perimeter_mm"], 2 * (16 + math.sqrt(200)))
        for point, distance in [([10, 8, 5], -5), ([-3, -4, 0], 5), ([10, 8, 10], 0),
                                ([10, 8, 10.00001], 0), ([10, 8, 10.001], .001)]:
            self.assertAlmostEqual(measure.signed_distance(body, point, MM.tol)["signed_distance_mm"], distance)

    def test_D04_bore_measurements_and_interference(self):
        body, _ = build([{"id": "pin", "type": "cylinder", "radius": 5, "depth": 8},
                         {"id": "eye", "type": "hole", "at": [0, 0, 0], "radius": 3, "depth": 8}])
        section = measure.section(body, [0, 0, 4], Z, MM.tol)
        self.assertEqual((section["regions"], section["loops"]), (1, 2))
        self.assertAlmostEqual(section["area_mm2"], 16 * math.pi)
        self.assertAlmostEqual(measure.wall(body, MM.tol, 5)["minimum_observed_mm"], 2)
        self.assertAlmostEqual(measure.analytic_wall(body), 2)
        self.assertAlmostEqual(measure.signed_distance(body, [0, 0, 4], MM.tol)["signed_distance_mm"], 3)
        a = build([BASE])[0]
        for offset, state, volume in [(18, "interfering", 320), (20, "contact", 0), (22, "clear", 0)]:
            b = build([dict(BASE, at=[offset, 0, 0])])[0]
            result = measure.interference(a, b, MM.tol)
            self.assertEqual(result["state"], state)
            self.assertAlmostEqual(result["volume_mm3"], volume)
            self.assertAlmostEqual(result["clearance_mm"], max(0, offset - 20))

    def test_D05_hierarchy_STEP_secondary_reader_BOM_and_sheet(self):
        doc = {"name": "Rail", "unit": "mm", "tolerance": .0001,
               "parts": {"Pin": {"features": [{"id": "boss", "type": "cylinder", "radius": 1.25, "depth": 8}],
                                 "density_kg_m3": 7800},
                         "Deck": {"features": [BASE], "density_kg_m3": 2700}},
               "assembly": [{"id": "Base", "part": "Deck"}, {"id": "Pair", "at": [10, 5, 10],
                             "rotate": [0, 0, 90], "children": [
                                 {"id": "Left", "part": "Pin", "at": [0, 4, 0]},
                                 {"id": "Right", "part": "Pin", "at": [0, -4, 0]}]}]}
        parts, _ = kernel.replay(doc, {}, MM)
        root = assembly.layout(doc, parts, MM)
        inst = assembly.instances(root, parts)
        path = self.base / "rail.step"
        assembly.write_step(path, root, parts)
        self.assertIn(b"CYLINDRICAL_SURFACE", path.read_bytes())
        self.assertIn(b"ADVANCED_FACE", path.read_bytes())
        self.assertNotIn(b"FACETED_BREP", path.read_bytes())
        result = assembly.round_trip(path, root, inst, MM)
        self.assertEqual(result["units"], ["millimetre"])
        self.assertTrue(result["face_ids_verified"])
        self.assertLess(max(r["bounds_delta_mm"] for r in result["instances"].values()), 1e-8)
        # Standalone STEPControl has no knowledge of our XDE tree traversal.
        reader = STEPControl_Reader()
        self.assertEqual(reader.ReadFile(str(path)), IFSelect_RetDone)
        self.assertTrue(reader.TransferRoots())
        whole = cq.Shape.cast(reader.OneShape())
        self.assertEqual(len(whole.Solids()), 3)
        self.assertAlmostEqual(whole.Volume(), 3200 + 2 * math.pi * 1.25**2 * 8)
        np.testing.assert_allclose(kernel.bounds(whole), [0, 0, 0, 20, 16, 18], atol=1e-7)
        # CadQuery's separate XDE importer checks occurrence names, local placements and positions.
        independent = {k: loc.toTuple()[0] for _, k, loc, _ in cq.Assembly.importStep(str(path))}
        self.assertEqual(set(independent), {"Rail/Base", "Rail/Pair/Left", "Rail/Pair/Right"})
        np.testing.assert_allclose(independent["Rail/Pair/Left"], [6, 5, 10], atol=1e-7)
        rows = drawing.bom(self.base / "bom.csv", inst)
        with (self.base / "bom.csv").open(encoding="utf-8") as f:
            self.assertEqual({row["part"]: row["quantity"] for row in csv.DictReader(f)}, {"Pin": "2", "Deck": "1"})
        file = self.base / "views.svg"
        drawing.sheet(file, "Rail", inst, rows, "abc")
        sheet = ElementTree.parse(file)
        for view in ["front", "right", "top"]:
            group = sheet.find(f".//{{*}}g[@id='{view}']")
            self.assertIsNotNone(group.find("{*}path[@class='visible']"))
            self.assertEqual(len(group.findall("{*}g[@class='dim']")), 2)
        self.assertIn("20", "".join(sheet.getroot().itertext()))
        calculated = measure.mass_summary({key: measure.properties(i.body, MM.tol) for key, i in inst.items()})
        self.assertAlmostEqual(calculated["mass_kg"], 3200 * 2700e-9 + 2 * math.pi * 1.25**2 * 8 * 7800e-9)

    def test_D05_foreign_inch_STEP_and_rejection_of_surfaces(self):
        path = self.base / "inch.stp"
        cq.Solid.makeCylinder(12.7, 50.8).exportStep(str(path), unit="MM", outputUnit="INCH")
        root, parts, units = assembly.read_step(path, MM)
        self.assertEqual([v.lower() for v in units], ["inch"])
        body = next(iter(assembly.instances(root, parts).values())).body
        np.testing.assert_allclose(kernel.bounds(body.shape), [-12.7, -12.7, 0, 12.7, 12.7, 50.8], atol=1e-8)
        bad = self.base / "surface.step"
        cq.Face.makePlane(30, 30).exportStep(str(bad), outputUnit="MM")
        with self.assertRaisesRegex(Rejected, "one solid"):
            assembly.read_step(bad, MM)

    def test_D05_absolute_chord_and_mesh_uncertainty(self):
        body, _ = build([{"id": "pin", "type": "cylinder", "radius": 25, "depth": 60}])
        counts = []
        for chord in (.2, .005):
            m, record = mesh.tessellate(body, chord, 45.)
            counts.append(len(m.faces))
            side = m.triangles[np.abs(m.face_normals[:, 2]) < .1]
            midpoints = ((side + np.roll(side, -1, axis=1)) / 2).reshape(-1, 3)
            radial_error = np.max(np.abs(np.linalg.norm(midpoints[:, :2], axis=1) - 25))
            self.assertLessEqual(radial_error, chord)
            self.assertAlmostEqual(record["sampled_support_error_mm"], radial_error, places=8)
            self.assertTrue(record["uncertainty"])
            self.assertLess(record["volume_delta_mm3"], 0)
            self.assertAlmostEqual(body.volume, math.pi * 25**2 * 60, places=7)
        self.assertGreater(counts[1], counts[0])
        with self.assertRaises(Rejected):
            mesh.tessellate(body, 0, 45)

    def test_D05_float32_rounding_protection(self):
        tiny = trimesh.creation.box([.001, .002, .003]).apply_translation([500000, 0, 0])
        objects = {"world": tiny}
        jolt_file = self.base / "tiny.jolt"
        self.assertIn("omitted", mesh.jolt(jolt_file, objects))
        self.assertFalse(jolt_file.exists())
        path = self.base / "tiny.glb"
        result = mesh.glb(path, objects)
        self.assertLess(result["local_vertex_rounding_mm"]["world"], 1e-9)
        loaded = trimesh.load_scene(path)
        np.testing.assert_allclose(loaded.extents, [1e-6, 3e-6, 2e-6], rtol=1e-5)
        np.testing.assert_allclose(loaded.bounds.mean(axis=0), [500, 0, 0], atol=1e-7)
        with self.assertRaisesRegex(Rejected, "collapsed"):
            printable.write_3mf(self.base / "tiny.3mf", objects)

    def test_reject_unsafe_mesh_and_step_references(self):
        glb = {"buffers": [{"byteLength": 16}], "accessors": [{"count": 3}], "nodes": [{"children": [0]}]}
        with self.assertRaisesRegex(Rejected, "cyclic"):
            printable.check_glb(glb, 1024)
        glb["buffers"][0]["uri"] = "unrelated.bin"
        with self.assertRaisesRegex(Rejected, "URI"):
            printable.check_glb(glb, 1024)
        source = self.base / "external.step"
        source.write_bytes(b"ISO-10303-21; HEADER; ENDSEC; DATA; #1=DOCUMENT_FILE('other.step'); ENDSEC;")
        with self.assertRaisesRegex(Rejected, "external STEP"):
            assembly.read_step(source, MM)


class Print(Files):
    def test_D06_shell_separation_drainage_and_orientation(self):
        outside = trimesh.creation.box([20, 20, 12])
        inner = trimesh.creation.box([15, 15, 6])
        inner.invert()
        detached = trimesh.creation.box([3, 4, 5]).apply_translation([24, 0, 0])
        meshes, _ = printable.prepare_copy(trimesh.util.concatenate([outside, inner, detached]), False)
        self.assertEqual(len(meshes), 2)
        prepared, review = printable.print_review(meshes, "z", 45.)
        cavities = [r["drainage"] for r in review["objects"].values() if r["drainage"]["risk_detected"]]
        self.assertEqual(len(cavities), 1)
        self.assertEqual(cavities[0]["sealed_cavities"], 1)
        self.assertAlmostEqual(cavities[0]["gravity_trap_estimate_mm3"], 1350)
        self.assertAlmostEqual(sum(m.volume for m in prepared.values()), 3510)
        oriented, auto = printable.print_review({"slab": trimesh.creation.box([2, 20, 10])}, "auto", 45.)
        self.assertIn(auto["up"], ["x", "-x"])
        self.assertAlmostEqual(oriented["slab"].bounds[0][2], 0)
        self.assertAlmostEqual(oriented["slab"].extents[2], 2)
        np.testing.assert_allclose(np.array(auto["transform_mm"]) @ auto["inverse_transform_mm"], np.eye(4), atol=1e-8)
        path = self.base / "shells.3mf"
        self.assertEqual(printable.write_3mf(path, prepared)["warnings"], 0)
        with zipfile.ZipFile(path) as archive:
            model = ElementTree.fromstring(archive.read("3D/3dmodel.model"))
            self.assertEqual(model.attrib["unit"], "millimeter")
            self.assertEqual(len(model.findall(".//{*}item")), 2)
            self.assertEqual(len(model.findall(".//{*}triangle")), 36)

    def test_D06_open_cup_up_and_down(self):
        cup, _ = build([BASE, {"id": "shell", "type": "shell", "faces": ["base.zmax"], "thickness": 2}])
        meshes = {"cup": mesh.tessellate(cup, .03, 12)[0]}
        _, up = printable.print_review(meshes, "z", 45.)
        _, down = printable.print_review(meshes, "-z", 45.)
        self.assertTrue(up["objects"]["cup"]["drainage"]["risk_detected"])
        self.assertFalse(down["objects"]["cup"]["drainage"]["risk_detected"])
        self.assertGreater(down["objects"]["cup"]["overhang_area_mm2"], 180)
        self.assertEqual(up["objects"]["cup"]["overhang_area_mm2"], 0)

    def test_D06_repair_is_explicit_and_reversible(self):
        box = trimesh.creation.box([2, 2, 1])
        box.update_faces(np.arange(1, len(box.faces)))
        path, out = self.base / "open.stl", self.base / "copy"
        path.write_bytes(box.export(file_type="stl"))
        original = path.read_bytes()
        self.run_cli("print", path, out, success=False)
        self.run_cli("print", path, out, "--unit", "cm", success=False)
        self.assertFalse(out.exists())
        self.run_cli("print", path, out, "--unit", "cm", "--repair")
        self.assertEqual(path.read_bytes(), original)
        self.assertEqual((out / "source.stl").read_bytes(), original)
        report = json.loads((out / "report.json").read_text())
        self.assertEqual(report["representation"], "mesh only")
        self.assertFalse(report["manufacturing_certified"])
        self.assertEqual(report["source_sha256"], hashlib.sha256(original).hexdigest())
        self.assertFalse((out / "model.step").exists())
        changes = report["changes"]
        self.assertEqual(changes["delta"]["boundary_edges"], -3)
        self.assertEqual(changes["delta"]["boundary_components"], -1)
        self.assertAlmostEqual(changes["after"]["signed_volume_mm3"], 4000)
        self.assertAlmostEqual(changes["delta"]["minimum_sampled_wall_mm"], 0)
        self.assertTrue(report["print"]["lib3mf_verified"])

    def test_D06_non_manifold_and_inverted_inputs(self):
        a = trimesh.creation.box([2, 2, 2])
        b = a.copy().apply_translation([2, 2, 2])
        pinch = trimesh.util.concatenate([a, b])
        pinch.merge_vertices()
        with self.assertRaisesRegex(Rejected, "vertex"):
            printable.prepare_copy(pinch, False)
        a.invert()
        with self.assertRaisesRegex(Rejected, "inverted shell"):
            printable.prepare_copy(a, False)
        solids, change = printable.prepare_copy(a, True)
        self.assertEqual(next(iter(solids.values())).volume, 8)
        self.assertEqual(change["delta"]["signed_volume_mm3"], 16)


class Workflow(Files):
    def test_example_selftest_and_replay(self):
        source = self.base / "example.json"
        self.run_cli("example", source)
        self.assertEqual(json.loads(source.read_text()), LINK)
        self.run_cli("example", source, success=False)
        run = self.run_cli("selftest")
        self.assertIn("STEP reimport", run["checks"])
        solved = self.run_cli("solve", source, "--set", "pitch=48")
        self.assertEqual(solved["sketches"]["outline"]["dof"], 0)
        self.assertAlmostEqual(solved["sketches"]["outline"]["points_mm"]["r"][0], 48)
        data = self.run_cli("inspect", source, "--suppress", "Link.deburr")
        self.assertTrue(data["features"]["Link"][-1]["suppressed"])
        self.assertAlmostEqual(data["measurements"]["clearance"]["signed_distance_mm"], 3)

    def test_cli_conflict_and_feature_rollback(self):
        bad = copy.deepcopy(LINK)
        bad["sketches"]["outline"]["constraints"]["clash"] = ["distance", "l", "r", 3]
        self.source.write_text(json.dumps(bad))
        fail = self.run_cli("solve", self.source, success=False)
        self.assertEqual(set(fail["conflicts"]), {"clash", "spacing"})
        self.assertEqual(fail["dof"], 0)
        self.assertEqual(fail["sketch"], "outline")
        bad = copy.deepcopy(LINK)
        bad["parts"]["Link"]["features"][-1]["distance"] = 100
        self.source.write_text(json.dumps(bad))
        dest = self.base / "new"
        fail = self.run_cli("build", self.source, dest, success=False)
        self.assertEqual(fail["failed_feature"], "Link.deburr")
        self.assertIn("web.side.leftEye", fail["last_valid"]["faces"])
        self.assertFalse(dest.exists())
        self.assertEqual(json.loads(self.source.read_text()), bad)
        recovered = self.run_cli("build", self.source, dest, "--suppress", "Link.deburr", "--only", "step")
        self.assertEqual(recovered["files"], ["bom.csv", "model.step", "report.json"])

    def test_input_is_data_only_and_never_replaces_outputs(self):
        sentinel = self.base / "sentinel"
        sentinel.write_bytes(b"preserve")
        source = self.source.read_bytes()
        for target in [self.source, self.base, sentinel]:
            fail = self.run_cli("build", self.source, target, success=False)
            self.assertIn("already exists", fail["error"])
        self.assertEqual(self.source.read_bytes(), source)
        self.assertEqual(sentinel.read_bytes(), b"preserve")
        invalid = self.base / "invalid.json"
        from precision.common import load_json
        for text in ['{"x":1,"x":2}', '{"value":Infinity}', '{"value":NaN}']:
            invalid.write_text(text)
            with self.assertRaises(Rejected):
                load_json(invalid)
        # The only expression syntax is a whole $parameter. Code strings never execute.
        data = copy.deepcopy(LINK)
        data["parameters"]["pitch"] = "__import__('pathlib').Path('sentinel').unlink()"
        invalid.write_text(json.dumps(data))
        self.run_cli("build", invalid, self.base / "result", success=False)
        self.assertEqual(sentinel.read_bytes(), b"preserve")
        self.assertFalse((self.base / "result").exists())
        fake = self.base / "mesh.glb"
        fake.write_bytes(b"glTF")
        self.assertIn(".step", self.run_cli("build", fake, self.base / "no", success=False)["error"])
        invalid.write_text(" " * (4 * 1024**2 + 1))
        self.assertIn("4 MiB", self.run_cli("inspect", invalid, success=False)["error"])

    def test_byte_determinism_STEP_queries_and_source_isolation(self):
        a, b = self.base / "first", self.base / "repeat"
        first = self.run_cli("build", self.source, a)
        repeat = self.run_cli("build", self.source, b)
        self.assertEqual(first["files"], repeat["files"])
        self.assertEqual(set(first["files"]), {"bom.csv", "drawing.svg", "model.glb", "model.jolt",
                                              "model.step", "print.3mf", "report.json"})
        for k in first["files"]:
            self.assertTrue((a / k).read_bytes() == (b / k).read_bytes(), k)
        q = self.base / "measurements.json"
        q.write_text(json.dumps({"check": {"instance": "Link", "type": "distance", "point": [0, 0, 2]}}))
        report = self.run_cli("inspect", a / "model.step", "--queries", q)
        self.assertEqual(report["source_unit"], ["millimetre"])
        self.assertIn("web.side.leftEye", report["instances"]["Link"]["faces"])
        sheet = ElementTree.parse(a / "drawing.svg")
        self.assertIn("Vertical bores", "".join(sheet.find(".//{*}g[@id='bores']").itertext()))
        self.assertAlmostEqual(report["measurements"]["check"]["signed_distance_mm"], 3)
        self.assertIsNone(report["assembly"]["mass_kg"])
        glb = trimesh.load_scene(a / "model.glb")
        np.testing.assert_allclose(glb.extents, [.048, .006, .016], atol=1e-8)
        self.assertEqual(first["source_sha256"], hashlib.sha256(self.source.read_bytes()).hexdigest())

    @unittest.skipUnless(ENGINE.is_file(), "build the release JoltCAD engine for importer verification")
    def test_JoltCAD_import_and_reexport_to_mesh_print(self):
        delivery = self.base / "delivery"
        self.run_cli("build", self.source, delivery, "--only", "jolt")
        scene = self.base / "link.forge"
        def engine(*args):
            return subprocess.check_output([ENGINE, *args], cwd=self.base, text=True, timeout=30)
        created = engine("build", scene, delivery / "model.jolt")
        self.assertIn("flagged=0", created)
        report = engine("run", scene, "list;bounds;check")
        self.assertIn("p1_Link", report)
        self.assertIn("size=[0.048, 0.016, 0.006]", report)
        self.assertIn("flagged=0", report)
        engine("run", scene, "export link.glb")
        glb, out = self.base / "link.glb", self.base / "mesh"
        self.run_cli("print", glb, out)
        result = json.loads((out / "report.json").read_text())
        self.assertEqual((out / "source.glb").read_bytes(), glb.read_bytes())
        self.assertEqual(result["changes"]["after"]["through_handles"], 2)
        self.assertEqual(result["source_unit"], "m")
        self.assertAlmostEqual(result["changes"]["after"]["signed_volume_mm3"], 3935.1, delta=.2)

    @unittest.skipUnless(SLICER, "set JOLTCAD_PRUSA_SLICER to test an independent slicer")
    def test_D06_PrusaSlicer_info_and_toolpaths(self):
        out = self.base / "print project"
        self.run_cli("build", self.source, out, "--only", "3mf")
        binary = Path(SLICER).resolve()
        settings = self.base / "isolated slicer settings"
        def prusa(*args):
            return subprocess.check_output([binary, "--datadir", settings, *args, out / "print.3mf"],
                                           cwd=self.base, text=True, timeout=90)
        stats = dict(line.split(" = ", 1) for line in prusa("--info").splitlines() if " = " in line)
        self.assertEqual(stats["manifold"], "yes")
        np.testing.assert_allclose([float(stats[f"size_{axis}"]) for axis in "xyz"], [48, 16, 6])
        report = json.loads((out / "report.json").read_text())
        self.assertAlmostEqual(float(stats["volume"]), report["print"]["objects"]["Link"]["volume_mm3"], delta=.02)
        toolpath = self.base / "link.gcode"
        prusa("--export-gcode", "--output", toolpath)
        self.assertIn(b"G1 X", toolpath.read_bytes())


if __name__ == "__main__":
    unittest.main(verbosity=2)
