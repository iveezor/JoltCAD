"""Offline JoltCAD interchange integration tests. See docs/interchange.md for full prerequisites."""

from __future__ import annotations

# ruff: noqa: E402  (load the sibling scripts package in isolated Python mode)

import argparse
import base64
import copy
import importlib.util
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
import zipfile

ROOT = Path(__file__).resolve().parents[1]
CLI = ROOT / "scripts/interchange.py"
sys.path.insert(0, str(CLI.parent))

from interchange import archive, bridge, cli, game, stream, validation
from interchange.common import (
    MIB,
    build,
    decode,
    digest,
    encode,
    engine,
    executable,
    read,
    run,
    write,
    write_json,
)
from interchange.editable import Plan
from interchange.formats import load
from interchange.geometry import distance, flatten
from interchange.gltf import Model, Writer

ENGINE = None
MODERN = EXTERNAL = False
MODULES, BLENDER, NODE = validation.DEFAULT_MODULES, "blender", "node"
PILLOW = importlib.util.find_spec("PIL") is not None
POINTS = [(0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)]
FACES = [(0, 2, 1), (0, 1, 3), (1, 2, 3), (2, 0, 3)]
UV = [(0, 0), (1, 0), (0, 1), (1, 1)]


def read_json(path):
    return json.loads(path.read_text(encoding="utf8"))


def tetra(name="Gem"):
    w = Writer()
    w.node(name, [w.primitive(POINTS, FACES, UV)])
    return w.model()


def gltf_file(model, path, data_uri=False):
    doc = copy.deepcopy(model.doc)
    if data_uri:
        uri = "data:application/octet-stream;base64," + base64.b64encode(model.binary).decode()
    else:
        uri = "buffers/packed%20mesh.bin"
        (path.parent / "buffers").mkdir(exist_ok=True)
        write(path.parent / "buffers/packed mesh.bin", model.binary)
    doc["buffers"][0]["uri"] = uri
    write_json(path, doc)


class Files(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="JoltCAD exchange test ")
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def invoke(self, *args, code=0):
        result = subprocess.run(
            [sys.executable, "-I", str(CLI), *map(str, args)],
            cwd=self.root,
            env={**os.environ, "JOLTCAD_BIN": ENGINE},
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            timeout=300,
        )
        self.assertEqual(result.returncode, code, (args, result.stdout[:500], result.stderr))
        self.assertNotIn("Traceback", result.stderr)
        return json.loads(result.stdout) if result.stdout else result.stderr

    def export(self, text, stem="Scene"):
        scene, _ = build(self.root, ENGINE, text.encode(), {}, stem)
        path = self.root / (stem + ".glb")
        run([ENGINE, "export", scene, path], self.root)
        return path

    def save(self, model, stem="Converted", **options):
        plan = Plan(model, **options)
        self.assertFalse(plan.blockers, plan.blockers)
        result = plan.save(self.root / stem, plan.report["accept"], binary=ENGINE)
        self.assertIn("flagged=0", result["rebuilt"]["check"])
        return plan, Model.load(self.root / stem / "Rebuilt.glb")


class Import(Files):
    def test_cli_example_receipt_and_overwrite_guards(self):
        demo = self.root / "example"
        self.invoke("example", demo)
        source = demo / "Prop.glb"
        original = digest(read(source))
        target = self.root / "result"
        report = self.invoke("inspect", source)
        self.assertTrue(any(loss["channel"] == "NORMAL" for loss in report["losses"]))
        self.assertEqual(report["parts"][1]["linkedTo"], "Case")
        self.assertLess(report["parts"][1]["scale"][0], 0)
        self.assertIn("review", self.invoke("import", source, target, "--accept", "0" * 64, code=1))
        self.assertFalse(target.exists())
        self.invoke("import", source, target, "--accept", report["accept"])
        self.assertEqual(digest(read(source)), original)
        self.assertEqual(read(target / "Snapshot.glb"), read(source))
        self.assertEqual(report["sourceSha256"], original)
        self.assertIn("link Case Mirror", (target / "Editable.jolt").read_text())
        before = read(target / "Editable.forge")
        self.invoke("import", source, target, "--accept", report["accept"], code=1)
        self.assertEqual(read(target / "Editable.forge"), before)
        self.invoke("example", source, code=1)
        self.assertEqual(digest(read(source)), original)
        self.assertTrue(self.invoke("selftest")["pass"])

    def test_receipt_is_bound_to_original_and_external_versions(self):
        path = self.root / "External.gltf"
        gltf_file(tetra(), path)
        report = self.invoke("inspect", path)
        resource = self.root / "buffers/packed mesh.bin"
        self.assertEqual(report["resources"], {"buffers/packed%20mesh.bin": digest(read(resource))})
        path.write_bytes(read(path) + b" ")
        output = self.root / "stale"
        self.invoke("import", path, output, "--accept", report["accept"], code=1)
        self.assertFalse(output.exists())
        other = self.invoke("inspect", path)
        raw = bytearray(read(resource))
        struct.pack_into("<f", raw, 0, 0.05)
        resource.write_bytes(raw)
        self.invoke("import", path, output, "--accept", other["accept"], code=1)
        self.assertFalse(output.exists())

    def test_current_engine_pins_every_smooth_point(self):
        if not MODERN:
            self.skipTest("pass --modern for weightbrush")
        model = Model.load(ROOT / "samples/Pip.glb")
        plan, rebuilt = self.save(model, exact_weights=True)
        self.assertEqual(plan.report["pinnedPoints"], {"h.aerial": 84})
        self.assertIn("weightbrush h.aerial", plan.journal.decode())
        self.assertFalse(any(r["channel"] == "WEIGHTS_0" for r in plan.losses))
        self.assertLess(
            read_json(self.root / "Converted/Import.json")["rebuilt"]["maxWeightError"], 1e-6
        )
        self.assertEqual(len(rebuilt.animations()), 3)
        a, b = (
            next(v for v in validation.describe(m)["parts"] if v["name"] == "h.aerial")
            for m in (model, rebuilt)
        )
        for joint, value in a["influences"].items():
            self.assertAlmostEqual(value, b["influences"][joint], places=6)
            self.assertLess(distance(a["weightMoments"][joint], b["weightMoments"][joint]), 1e-6)

    def test_gltf_nested_mirrors_external_uri_and_inline_data(self):
        model = Model.load(self.export(cli.PROP))
        model.doc["nodes"].append(
            {
                "name": "Housing",
                "children": [0, 1],
                "translation": [1, 2, -3],
                "rotation": [0, 0.5, 0, 3**0.5 / 2],
            }
        )
        model.doc["scenes"][0]["nodes"] = [2]
        for inline in (False, True):
            path = self.root / f"source{inline}.gltf"
            gltf_file(model, path, data_uri=inline)
            imported = Model.load(path)
            plan, rebuilt = self.save(imported, f"rebuilt{inline}")
            self.assertEqual(plan.report["parts"][0]["parent"], 2)
            self.assertLess(distance(flatten(imported.extent()), flatten(rebuilt.extent())), 2e-6)
            self.assertEqual(len(rebuilt.doc["meshes"]), 1)
            self.assertTrue(all("uri" not in b for b in Model.from_glb(plan.snapshot).doc["buffers"]))
        archive.pack(self.root / "sourceFalse.gltf", self.root / "external.zip")
        archive.unpack(self.root / "external.zip", self.root / "copied")
        self.assertEqual(
            Model.load(self.root / "copied/Project/sourceFalse.gltf").triangles, model.triangles
        )

    def test_rigid_mirror_animation_channels_and_relative_joint_pivots(self):
        path = self.export("""box Wing .8 .08 .1 @.5,0,.4
mirror Wing Pair x
joint Root - 0 0 0
joint L Root .1 0 .4
joint R Root -.1 0 .4
bind Wing L
bind Pair R
clip fly 1.5 loop
track fly L 0,0,0,0 .75,14,18,23,.1,.02,0 1.5,0,0,0
track fly R 0,0,0,0 .75,14,-18,-23 1.5,0,0,0
""")
        m = Model.load(path)
        plan, result = self.save(m)
        self.assertIn("bind Pair R", plan.journal.decode())
        a, b = m.animations()[0], result.animations()[0]
        self.assertEqual(a[:2], b[:2])
        for old, new in zip(a[2], b[2], strict=True):
            self.assertEqual(old[:4], new[:4])
            self.assertLess(distance(flatten(old[4]), flatten(new[4])), 1e-5)
        self.assertTrue(validation.compare(validation.describe(m), validation.describe(result))["pass"])

    @unittest.skipUnless(PILLOW, "install Pillow for mapped fixture")
    def test_real_textured_and_smooth_rig_snapshots(self):
        source = Model.load(ROOT / "samples/Pip.glb")
        plan, rebuilt = self.save(source)
        self.assertEqual(len(rebuilt.parts), 90)
        self.assertEqual(len(rebuilt.doc["skins"][0]["joints"]), 17)
        self.assertEqual(len(rebuilt.animations()), 3)
        self.assertEqual(source.extent(), rebuilt.extent())
        self.assertTrue(any(loss["channel"] == "WEIGHTS_0" for loss in plan.losses))
        image = Model.load(ROOT / "samples/Parcel/Model.glb")
        plan, rebuilt = self.save(image, "Parcel")
        from interchange.gltf import load_image

        self.assertEqual(load_image(image.image(0)).tobytes(), load_image(rebuilt.image(0)).tobytes())
        self.assertEqual(len(plan.generated), 1)
        mapped = Model.load(self.export("mat M FF8811;wear M 49 64 .5;box Gold 1 1 1 :M"))
        plan, rebuilt = self.save(mapped, "Mapped")
        for i in range(len(mapped.doc["images"])):
            self.assertEqual(
                load_image(mapped.image(i)).tobytes(), load_image(rebuilt.image(i)).tobytes()
            )

    def test_material_slots_and_unrepresentable_channels(self):
        w = Writer()
        w.document["materials"] = [
            {"name": "Red", "pbrMetallicRoughness": {"baseColorFactor": [1, 0, 0, 1]}},
            {"name": "Pearl", "alphaMode": "BLEND", "emissiveFactor": [1, 0, 0]},
        ]
        w.node(
            "Shell",
            [
                w.primitive(POINTS, FACES, UV, material=0, colors=[(1, 0, 1, 1)] * 4),
                w.primitive([(x + 2, y, z) for x, y, z in POINTS], FACES, UV, material=1),
            ],
        )
        model = w.model()
        plan, rebuilt = self.save(model)
        self.assertEqual({rebuilt.name(i) for i, *_ in rebuilt.parts}, {"Shell.slot1", "Shell.slot2"})
        self.assertEqual(len(rebuilt.doc["materials"]), 2)
        channels = {item["channel"] for item in plan.losses}
        self.assertTrue({"COLOR_0", "material slots", "alphaMode", "emissiveFactor"} <= channels)
        self.assertEqual(len(Model.from_glb(plan.snapshot).doc["materials"]), 2)

    def test_sparse_and_interleaved_normalized_accessors(self):
        model = tetra()
        binary = bytearray(model.binary)
        views = model.doc["bufferViews"]

        def append(data, **metadata):
            views.append({"buffer": 0, "byteOffset": len(binary), "byteLength": len(data), **metadata})
            binary.extend(data)
            return len(views) - 1

        view = append(bytes([255, 0, 30, 30] * 4), byteStride=4)
        indices = append(bytes([1, 0, 0, 0]))
        values = append(bytes([0, 255, 0, 0]))
        acc = {
            "componentType": 5121,
            "type": "VEC2",
            "count": 4,
            "bufferView": view,
            "normalized": True,
            "sparse": {
                "count": 1,
                "indices": {"componentType": 5121, "bufferView": indices},
                "values": {"bufferView": values},
            },
        }
        model.doc["accessors"].append(acc)
        model.binary = bytes(binary)
        k = len(model.doc["accessors"]) - 1
        self.assertEqual(model.rows(k), [(1, 0), (0, 1), (1, 0), (1, 0)])
        model.cache.pop(k)
        acc["count"] = 20_000_000
        with self.assertRaises(ValueError):
            model.rows(k)

    def test_open_geometry_snapshot_and_explicit_shell(self):
        w = Writer()
        w.node("leaf", [w.primitive(POINTS[:3], [(0, 1, 2)])])
        path = self.root / "Leaf.glb"
        write(path, w.model().snapshot())
        report = self.invoke("inspect", path)
        self.assertNotIn("accept", report)
        self.assertIn("open edges", report["blockers"][0])
        target = self.root / "snapshot"
        self.invoke("import", path, target, "--snapshot-only")
        self.assertFalse((target / "Editable.jolt").exists())
        plan, rebuilt = self.save(Model.load(path), shell_mm=3)
        self.assertEqual(rebuilt.triangles, 8)
        self.assertIn("open edges", {item["channel"] for item in plan.losses})

    def test_native_cage_preserves_open_slots_and_optics(self):
        if not MODERN:
            self.skipTest("pass --modern with a current engine")
        code = """mat ocean 0044AA .22 .44
mat glass AABBFF .1 .15
finish glass alpha=blend opacity=.6 coat=.3 transmission=.25 ior=1.6 thickness=.05 distance=3 attenuation=1188CC
emission glass 4477EE 1.5
polycage Board sheet 0,0,0 1,0,0 1,1,0 0,1,0 / 0:0:0,1:1:0,2:1:1 0:0:0,2:1:1,3:0:1 :ocean
slot Board f1 glass
corner_attr Board f0 v0 color .2 1 .1
"""
        model = Model.load(self.export(code))
        plan, rebuilt = self.save(model, cages=True, finishes=True)
        self.assertIn("polycage Board sheet", plan.journal.decode())
        self.assertEqual(len(rebuilt.doc["nodes"]), 1)
        self.assertEqual(len(rebuilt.parts), 2)
        self.assertTrue(any("COLOR_0" in p["attributes"] for _, _, p, *_ in rebuilt.parts))
        for mat in rebuilt.doc["materials"]:
            if mat.get("name") == "glass":
                self.assertEqual(mat["alphaMode"], "BLEND")
                self.assertAlmostEqual(mat["extensions"]["KHR_materials_ior"]["ior"], 1.6, places=5)


class Legacy(Files):
    def test_obj_negative_indices_mtl_and_units(self):
        path = self.root / "Badge.obj"
        write(self.root / "Badge.mtl", "newmtl Brass\nKd 1 .4 .2\nPm .8\nPr .3\n")
        data = "mtllib Badge.mtl\no Badge\nusemtl Brass\n"
        data += "".join(f"v {x * 1000} {y * 1000} {z * 1000}\n" for x, y, z in POINTS)
        data += "".join(f"vt {u} {v}\n" for u, v in UV)
        data += "".join("f " + " ".join(f"{v - 4}/{v + 1}" for v in face) + "\n" for face in FACES)
        write(path, data)
        model = load(path, "mm", "Z")
        plan, result = self.save(model)
        self.assertEqual(result.extent(), [[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]])
        self.assertIn("mat Brass", plan.journal.decode())
        self.assertEqual(model.rows(1)[0], (0.0, 1.0))
        self.assertEqual(archive.inventory(path)[0]["files"]["Badge.obj"]["dependencies"], ["Badge.mtl"])

    def test_binary_and_ascii_stl(self):
        data = bytearray(b"solid binary".ljust(80, b" ") + struct.pack("<I", 4))
        text = "solid Base\n"
        for face in FACES:
            pts = [POINTS[i] for i in face]
            data.extend(struct.pack("<12fH", 0, 0, 0, *flatten(pts), 0))
            text += "facet normal 0 0 0\nouter loop\n"
            text += "".join(f"vertex {x} {y} {z}\n" for x, y, z in pts) + "endloop\nendfacet\n"
        for i, value in enumerate((data, text + "endsolid Base\n")):
            path = self.root / f"Base{i}.stl"
            write(path, value)
            _, model = self.save(load(path, "in"), f"Base{i}")
            self.assertAlmostEqual(model.extent()[1][2], 0.0254, places=7)

    def test_ply_endianness_and_color_loss(self):
        for i, mode in enumerate(("ascii", "binary_big_endian", "binary_little_endian")):
            header = f"""ply
format {mode} 1.0
element vertex 4
property float x
property float y
property float z
property uchar red
property uchar green
property uchar blue
element face 4
property list uchar int vertex_indices
end_header
"""
            if mode == "ascii":
                body = (
                    "".join(f"{x} {y} {z} 255 0 0\n" for x, y, z in POINTS)
                    + "".join(f"3 {a} {b} {c}\n" for a, b, c in FACES)
                ).encode()
            else:
                endian = ">" if i == 1 else "<"
                body = b"".join(struct.pack(endian + "3f3B", *p, 255, 0, 0) for p in POINTS) + b"".join(
                    struct.pack(endian + "B3i", 3, *tri) for tri in FACES
                )
            path = self.root / f"source{i}.ply"
            write(path, header.encode() + body)
            plan, model = self.save(load(path), f"ply{i}")
            self.assertEqual(model.triangles, 4)
            self.assertIn("COLOR_0", {r["channel"] for r in plan.losses})


class Safety(Files):
    def test_paths_uri_escape_and_source_immutability(self):
        bad = (
            "../secret",
            "/etc/passwd",
            "C:/file.png",
            "a\\..\\bad",
            "folder//asset.png",
            "NUL.jpg",
            "a:stream",
            "a./b",
            "COM1",
            "foo/bar.",
            "foo/./x",
        )
        for path in bad:
            with self.assertRaises(ValueError, msg=path):
                archive.portable(path)
        model = tetra()
        for i, uri in enumerate(
            (
                "%2E%2E/home.bin",
                "https://example.invalid/file.bin",
                "file:///etc/passwd",
                "%5c%5cserver%5cvolume",
                "buffer.bin?x",
                "data:text/html;base64,bad",
            )
        ):
            model.doc["buffers"][0]["uri"] = uri
            path = self.root / f"unsafe{i}.gltf"
            write_json(path, model.doc)
            with self.assertRaises(ValueError):
                Model.load(path)
        fake = self.root / "joltcad"
        write(fake, "#!/bin/sh\ntouch ran\n")
        fake.chmod(0o700)
        self.invoke("example", self.root / "x", "--engine", fake, code=1)
        self.assertFalse((self.root / "ran").exists())
        self.assertFalse((self.root / "x").exists())
        if os.name != "nt":
            link = self.root / "linked.glb"
            link.symlink_to(fake)
            with self.assertRaises(ValueError):
                Model.load(link)

    def test_hostile_shape_names_and_invalid_buffers(self):
        model = tetra("a;delete Target //")
        report, result = self.save(model)
        self.assertFalse(b";" in report.journal or b"//" in report.journal)
        self.assertEqual(len(result.parts), 1)
        data = model.snapshot()
        for raw in (data[:15], data[:-4], b"xxxx" + data[4:]):
            with self.assertRaises(ValueError):
                Model.from_glb(raw)
        doc = copy.deepcopy(model.doc)
        doc["nodes"][0]["children"] = [0]
        with self.assertRaisesRegex(ValueError, "cycle"):
            Model(doc, model.binary)
        broken = copy.deepcopy(model.doc)
        broken["bufferViews"][0]["byteLength"] = 4
        with self.assertRaisesRegex(ValueError, "accessor"):
            Model(broken, model.binary)
        with self.assertRaisesRegex(ValueError, "duplicate"):
            decode(b'{"repeat":1,"repeat":2}')
        with self.assertRaisesRegex(ValueError, "nonfinite"):
            decode(b'{"x":1e9999}')

    def test_archive_rejects_orphans_symlinks_and_path_injection(self):
        src = self.root / "box.jolt"
        write(src, "box A 1 1 1")
        base = self.root / "base.zip"
        archive.pack(src, base)
        with zipfile.ZipFile(base) as z:
            manifest = decode(z.read("Manifest.json"))
            content = {n: z.read(n) for n in z.namelist() if n.startswith("objects/")}
        for problem in ("tamper", "evilpath", "unexpected", "link", "missing", "collision"):
            env = copy.deepcopy(manifest)
            items = content.copy()
            obj = env["project"]
            if problem == "tamper":
                items[next(iter(items))] = b"x" * len(read(src))
            if problem in ("evilpath", "collision"):
                bad = "../escape.jolt" if problem == "evilpath" else "BOX.jolt"
                obj["files"][bad] = obj["files"]["box.jolt"]
                env["revision"] = digest(encode(obj))
            if problem == "unexpected":
                items["/bad.py"] = b"bad"
            if problem == "missing":
                items.clear()
            path = self.root / (problem + ".zip")
            with zipfile.ZipFile(path, "x") as z:
                archive.put(z, "Manifest.json", encode(env))
                for key, value in items.items():
                    if problem == "link":
                        info = zipfile.ZipInfo(key)
                        info.external_attr = 0o120777 << 16
                        z.writestr(info, value)
                    else:
                        archive.put(z, key, value)
            target = self.root / problem
            with self.assertRaises(ValueError, msg=problem):
                archive.unpack(path, target)
            self.assertFalse(target.exists())
        self.assertFalse((self.root / "escape.jolt").exists())


class Packages(Files):
    def test_data_only_references_cover_texture_and_effect_workflows(self):
        source = self.root / "sibling.jolt"
        write(
            source,
            """// comment.png
text sign 1 1 .2 label.png
mat paint 112233 0 .4 Base.png
maps paint Normal.png - Metal.png
layer mix paint other paint=Blend.png
finish paint brush=Flow.png thickness_map=Thick.png
heightnormal paint Height.png .5
microdisplace sign Depth.png .1
texrepair sign Edited.png Allowed.png
stroke sign pass project Copy.png 0,0,0 0,0,1 0,1,0 30 30 stencil=Edges.png
emission paint FFFFFF 1 Lit.png
panel sign.P sign front Poster.png
particles motes sparks 0 0 1 1 .1 1 1 FFFFFF Sprite.png
photoguide guide front shot Ref.png Mask.png
""",
        )
        names = "Base Normal Metal Blend Flow Thick Height Depth Edited Allowed Copy Edges Lit Poster Sprite Ref Mask"
        self.assertEqual(archive.inventory(source)[2], sorted(n + ".png" for n in names.split()))
        source.write_text("maps paint Normal.png - normal.png")
        with self.assertRaisesRegex(ValueError, "case collision"):
            archive.inventory(source)

    def test_relink_incremental_duplicate_asset_offline_rebuild(self):
        project = self.root / "Source files"
        project.mkdir()
        source = project / "Project.jolt"
        write(source, "mat paint FFFFFF .1 .25 color.png;box Crate .5 .6 .7 :paint")
        report = self.invoke("assets", source, code=2)
        self.assertEqual(report["missing"], ["color.png"])
        self.invoke("pack", source, self.root / "missing.zip", code=1)
        self.assertFalse((self.root / "missing.zip").exists())
        replacement = self.root / "replacement.png"
        write(replacement, read(ROOT / "examples/parcel.png"))
        write(project / "Reference.png", read(replacement))
        write(project / "LICENSE", "Internal fixture. No redistribution.")
        options = {
            "includes": ["reference=Reference.png", "license=LICENSE"],
            "relinks": ["color.png=" + str(replacement)],
            "license_id": "LicenseRef-Test",
            "licenses": ["Reference.png=LicenseRef-Local"],
        }
        full = self.root / "full.zip"
        result = archive.pack(source, full, **options)
        archive.pack(source, self.root / "again.zip", **options)
        self.assertEqual(read(full), read(self.root / "again.zip"))
        self.assertEqual(result["files"], 4)
        self.assertEqual(result["stored"], 3)
        with zipfile.ZipFile(full) as z:
            manifest = decode(z.read("Manifest.json"))
            self.assertEqual(
                manifest["project"]["files"]["Reference.png"]["license"], "LicenseRef-Local"
            )
            self.assertNotIn(str(self.root), str(manifest))
        source.write_text(source.read_text() + ";move Crate 2 0 0")
        delta = self.root / "delta.zip"
        updated = archive.pack(source, delta, base=full, **options)
        self.assertEqual(updated["stored"], 1)
        self.assertLess(updated["archiveBytes"], result["archiveBytes"])
        self.assertFalse((project / "color.png").exists())
        shutil.rmtree(project)
        replacement.unlink()
        with self.assertRaisesRegex(ValueError, "requires --base"):
            archive.unpack(delta, self.root / "bad")
        extracted = self.root / "Offline elsewhere"
        result = archive.unpack(delta, extracted, base=full, rebuild=True, binary=ENGINE)
        self.assertAlmostEqual(result["rebuilt"]["metersZUp"][0][0], 1.75)
        self.assertEqual(read(extracted / "Project/color.png"), read(ROOT / "examples/parcel.png"))
        self.assertEqual(result["revision"], updated["revision"])

    def test_thumbnail_and_generated_map_digests(self):
        source = self.root / "Project.jolt"
        write(source, "mat surface FF0088;wear surface 123 64 .25;box Cube .5 .5 .5 :surface")
        archive.pack(source, self.root / "maps.zip", thumbnail=True, bake_maps=True, binary=ENGINE)
        archive.unpack(self.root / "maps.zip", self.root / "restored")
        root = self.root / "restored/Project/Generated"
        self.assertTrue((root / "Thumbnail.png").is_file())
        self.assertEqual(len(list(root.glob("Texture*.png"))), 4)
        files = read_json(self.root / "restored/Manifest.json")["project"]["files"]
        self.assertEqual(files["Generated/Texture001.png"]["roles"], ["generated-map"])
        self.assertEqual(
            files["Generated/Materials.json"]["dependencies"],
            [f"Generated/Texture{i:03d}.png" for i in range(1, 5)],
        )
        self.assertEqual(read_json(root / "Materials.json")["sourceSha256"], digest(read(source)))


class Streaming(Files):
    def test_lossless_compact_recipe_and_shared_mesh(self):
        source = Plan(tetra()).journal.decode()
        data = ("// keep me\r\n" + source.replace("\n", ";  ") + " // mesh Ignore 0,0,0\n").encode()
        (self.root / "objects").mkdir()
        results = []
        for body in [data, data.replace(b"Gem", b"Spare")]:
            ref, meshes = stream.compact(body, self.root)
            self.assertEqual(len(meshes), 1)
            results.append(meshes)
            item = {
                "recipe": ref,
                "meshes": meshes,
                "assets": {},
                "sourceSha256": digest(body),
                "journalBytes": len(body),
                "id": "case",
            }
            self.assertEqual(stream.expand(item, stream.Cache(self.root, 1).get), (body, {}))
        self.assertEqual(results[0], results[1])

    def test_large_project_isolation_cache_and_offline_relink(self):
        model = Model.load(self.export("sphere Part 1 112 48"))
        plan = Plan(model)
        self.assertGreater(len(plan.journal), 100000)
        count = (4 * MIB) // len(plan.journal) + 2
        sections = []
        for i in range(count):
            name = f"Panel{i}"
            data = plan.journal.replace(b"Part", name.encode())
            if i:
                # Distinct physical payloads as well as distinct logical sections.
                fields = data.split()
                for j in range(fields.index(b"mesh") + 2, fields.index(b"/")):
                    x, y, rest = fields[j].split(b",", 2)
                    fields[j] = x + b"," + f"{float(y) + i / 1024:.9g}".encode() + b"," + rest
                start, end = data.index(b"mesh "), data.index(b" / ")
                data = (
                    data[:start]
                    + b" ".join(fields[fields.index(b"mesh") : fields.index(b"/")])
                    + data[end:]
                )
            write(self.root / (name + ".jolt"), data)
            sections.append(
                {"id": name, "source": name + ".jolt", "offset": [4 * i, 0, 0], "project": "hall"}
            )
        source = self.root / "project.json"
        write_json(source, {"schema": "joltcad.assembly.v1", "sections": sections})
        store = self.root / "Assembly"
        result = stream.create(source, store, ENGINE)
        self.assertGreater(result["totalJournalBytes"], 4 * MIB)
        old = store / "Index.json"
        obj = read_json(old)
        self.assertGreater(sum(p.stat().st_size for p in (store / "objects").glob("*.bin")), 4 * MIB)
        self.assertLess(obj["sections"][0]["recipe"]["bytes"], 1024)
        archive.pack(old, self.root / "portable.zip")
        missing = store / stream.blob_path(obj["sections"][-1]["snapshot"])
        missing.unlink()
        view = self.root / "View"
        selected = stream.load(old, view, project="hall", visible=(-2, -2, -2, 2, 2, 2), editable=True)
        self.assertEqual([s["id"] for s in selected["sections"]], ["Panel0"])
        self.assertGreater(selected["cold"]["readBytes"], 0)
        self.assertGreater(selected["cold"]["peakBytes"], 0)
        self.assertGreater(selected["warm"]["peakBytes"], 0)
        self.assertEqual(selected["warm"]["reads"], 0)
        with self.assertRaisesRegex(ValueError, "missing snapshot asset"):
            stream.load(old, self.root / "missing", names=[f"Panel{count - 1}"])
        patch = self.root / "change.jolt"
        write(patch, "move Panel0 0 0 5")
        with self.assertRaisesRegex(ValueError, "stale section"):
            stream.edit(old, "Panel0", patch, store / "stale.json", "0" * 64, ENGINE)
        new = store / "Next.json"
        output = stream.edit(old, "Panel0", patch, new, result["sections"]["Panel0"], ENGINE)
        self.assertAlmostEqual(output["bounds"][0][2], 4.0, places=5)
        self.assertEqual(read_json(old), obj)
        self.assertEqual(read_json(new)["sections"][1:], obj["sections"][1:])
        archive.unpack(self.root / "portable.zip", self.root / "Copied")
        restored = stream.load(
            self.root / "Copied/Project/Index.json",
            self.root / "Both",
            names=["Panel0", "Panel1"],
            combine=True,
        )
        self.assertEqual(len(restored["sections"]), 2)
        merged = Model.load(self.root / "Both/Combined.glb")
        self.assertEqual(len(merged.parts), 2)
        self.assertAlmostEqual(merged.extent()[1][0], 5.0, places=5)
        self.assertAlmostEqual(merged.extent()[1][1], 1 + 1 / 1024, places=5)
        print("Stream memory", result["totalJournalBytes"], selected["cold"], selected["warm"])

    def test_linked_dependencies_static_glb_and_cycles(self):
        write(self.root / "Scene.glb", tetra().snapshot())
        sections = [
            {"id": "Core", "source": "Scene.glb"},
            {"id": "Door", "source": "Scene.glb", "requires": ["Core"]},
        ]
        spec = self.root / "assembly.json"
        write_json(spec, {"schema": "joltcad.assembly.v1", "sections": sections})
        stream.create(spec, self.root / "Store", ENGINE)
        report = stream.load(self.root / "Store/Index.json", self.root / "View", names=["Door"])
        self.assertEqual(len(report["sections"]), 2)
        self.assertEqual(report["cold"]["reads"], 1)
        sections[0]["requires"] = ["Door"]
        write_json(self.root / "loop.json", {"schema": "joltcad.assembly.v1", "sections": sections})
        with self.assertRaisesRegex(ValueError, "cycle"):
            stream.create(self.root / "loop.json", self.root / "Rejected", ENGINE)
        self.assertFalse((self.root / "Rejected").exists())


class Game(Files):
    def test_per_mesh_split_and_limits(self):
        result = game.deliver(ROOT / "examples/highpoly.forge", self.root / "Studio", binary=ENGINE)
        metrics = result["measurements"]
        self.assertEqual(metrics["components"], 3)
        self.assertGreater(metrics["totalTriangles"], 20000)
        self.assertLessEqual(metrics["perMesh"], 20000)
        self.assertEqual(metrics["perMesh"], 19584)
        self.assertEqual(game.verify(self.root / "Studio"), result)
        with self.assertRaisesRegex(ValueError, "128..20000"):
            game.policy("studio", {"budgets": {"perMesh": 20001}})
        write_json(self.root / "budget.json", {"budgets": {"perMesh": 100}})
        with self.assertRaisesRegex(ValueError, "perMesh"):
            game.deliver(
                ROOT / "examples/highpoly.forge",
                self.root / "Mobile",
                "mobile",
                self.root / "budget.json",
                ENGINE,
            )
        self.assertFalse((self.root / "Mobile").exists())

    def test_named_proxies_effects_pose_bounds_and_tamper(self):
        src = self.root / "demo"
        cli.example(src, ENGINE)
        target = self.root / "Delivery"
        result = game.deliver(src / "Rig.forge", target, "studio", src / "Delivery.json", ENGINE)
        self.assertEqual(len(result["poses"]), 2)
        self.assertEqual(result["effects"], 2)
        self.assertEqual(result["measurements"]["colliders"], 3)
        self.assertEqual(sum(p["samples"] for p in result["poses"]), 92)
        data = read_json(target / "Game.json")
        self.assertEqual(data["proxies"][0]["name"], "Guard")
        self.assertEqual(data["proxies"][1]["shape"], "capsule")
        socket = next(k for k in data["markers"] if k["role"] == "socket")
        self.assertLess(distance(socket["position"], [1, 0, 0.6]), 1e-6)
        self.assertLess(distance(data["native"]["Arm"]["pivot"], [0, 0, 0.6]), 1e-6)
        self.assertEqual(
            [len(Model.load(target / "Runtime" / f).animations()) for f in data["clips"]], [1, 1]
        )
        self.assertEqual(self.invoke("game-check", target)["effects"], 2)
        write_json(self.root / "limits.json", {"limits": {"Hinge": [[-10, -55, -10], [10, 10, 10]]}})
        with self.assertRaisesRegex(ValueError, "Hinge.*outside"):
            game.deliver(
                src / "Rig.forge", self.root / "Invalid", "desktop", self.root / "limits.json", ENGINE
            )
        self.assertFalse((self.root / "Invalid").exists())
        (target / "Runtime/Effects.json").write_bytes(b"{}")
        self.assertIn("changed", self.invoke("game-check", target, code=1))

    def test_game_inventory_portable_targets_and_station(self):
        demo = self.root / "Example"
        cli.example(demo, ENGINE)
        for target in ("mobile", "desktop"):
            out = self.root / target
            result = game.deliver(demo / "Rig.jolt", out, target, demo / "Delivery.json", ENGINE)
            self.assertEqual(result["effects"], 0)
            doc = read_json(out / "Game.json")
            self.assertTrue(doc["losses"])
            self.assertEqual(len(doc["clips"]), 2)
            self.assertEqual(len(doc["parts"][0]["materials"]), 1)
            write(out / "Runtime/Extra.txt", "unexpected")
            with self.assertRaisesRegex(ValueError, "inventory"):
                game.verify(out)
        out = self.root / "Station"
        result = game.deliver(ROOT / "examples/prism/Station.forge", out, binary=ENGINE)
        self.assertEqual(result["effects"], 12)
        self.assertEqual(result["measurements"]["components"], 193)
        fx = read_json(out / "Game.json")["effects"]
        self.assertTrue({"panel", "hologram", "particles", "light"} <= {item["kind"] for item in fx})

    def test_modern_sheet_policy(self):
        if not MODERN:
            self.skipTest("pass --modern for sheets")
        src = self.root / "Board.jolt"
        write(
            src,
            "mat blue 0066FF .1 .35\nmat yellow FFBE20 .3 .5\n"
            "polycage Desk sheet 0,0,0 2,0,0 2,1,0 0,1,0 / 0:0:0,1:1:0,2:1:1 0:0:0,2:1:1,3:0:1 :blue\n"
            "slot Desk f1 yellow\n",
        )
        result = game.deliver(src, self.root / "Desktop", target="desktop", binary=ENGINE)
        self.assertEqual(result["measurements"]["components"], 1)
        self.assertEqual(result["measurements"]["materials"], 2)
        self.assertAlmostEqual(
            read_json(self.root / "Desktop/Game.json")["proxies"][0]["size"][2], 0.001
        )
        with self.assertRaisesRegex(ValueError, "sheet|membrane"):
            game.deliver(src, self.root / "Studio", binary=ENGINE)
        self.assertFalse((self.root / "Studio").exists())


class External(Files):
    def setUp(self):
        if not EXTERNAL:
            self.skipTest("pass --external with Blender, Node modules and Pillow installed")
        super().setUp()
        self.options = {"modules": MODULES, "node": NODE, "blender_path": BLENDER}

    def test_validator_blender_independent_target_and_delivery(self):
        source = self.export("mat cobalt 224477 .28 .44;sphere Dome 1 64 32 :cobalt", "Source")
        after = self.export(
            "mat cobalt 224477 .28 .44;sphere Dome 1 64 32 :cobalt;decimate Dome 2200 1", "Mobile"
        )
        gltf_file(Model.load(source), self.root / "Source.gltf")
        report = validation.validation(
            self.root / "Source.gltf",
            self.root / "Comparison",
            after,
            optimized=True,
            max_position=0.01,
            **self.options,
        )
        self.assertTrue(report["pass"], report)
        self.assertLess(report["size"]["delta"], 0)
        self.assertGreater(min(v["silhouetteIoU"] for v in report["visual"]["views"]), 0.99)
        self.assertTrue(report["comparison"]["optimizationDeltas"])
        for asset in report["assets"]:
            self.assertEqual(asset["validator"]["version"], "2.0.0-dev.3.10")
            for kind in ("validator", "roundtripValidator"):
                self.assertEqual(asset[kind]["numErrors"] + asset[kind]["numWarnings"], 0)
        print("Optimized delivery", report["size"], report["visual"]["views"])

    def test_validator_rejects_invalid_normals_and_visual_regression(self):
        w = Writer()
        w.node("Broken", [w.primitive(POINTS, FACES, UV, [(2, 0, 0)] * 4)])
        path = self.root / "Broken.glb"
        write(path, w.model().snapshot())
        failed = validation.validation(path, self.root / "Issues", **self.options)
        self.assertFalse(failed["pass"])
        self.assertGreater(failed["assets"][0]["validator"]["numErrors"], 0)
        self.assertTrue((self.root / "Issues/Validation.json").is_file())
        source = self.export("mat material 8800FF .1 .5;box Cube 1 1 1 :material", "TintA")
        target = self.export("mat material FFFF00 .9 .5;box Cube 1 1 1 :material", "TintB")
        changed = validation.validation(
            source, self.root / "Difference", target, optimized=True, **self.options
        )
        self.assertFalse(changed["pass"])
        self.assertFalse(changed["visual"]["pass"])
        self.assertIn("slot0.factors", str(changed["comparison"]["failures"]))
        self.assertEqual([v["silhouetteIoU"] for v in changed["visual"]["views"]], [1, 1, 1])

    def test_native_batched_playback_delivery_and_range_integrity(self):
        if not MODERN:
            self.skipTest("pass --modern with native playback delivery")
        source = self.export("""mat gold C48922 .3 .42
box Base .2 .2 .1 @0,0,.05 :gold
box Upper .02 .1 .2 @0,0,.2 :gold
box Plate .2 .1 .01 @0,0,.315 :gold
joint Root - 0 0 0
joint Pivot Root 0 0 .1
bind * Pivot
clip Swing 1 once
track Swing Pivot 0,0,0,0 1,0,25,0
""")
        run([ENGINE, "run", source.with_suffix(".forge"), "deliver Packed playback cache=on"], self.root)
        model = self.root / "Packed/Model.glb"
        ranges = self.root / "Packed/ranges.json"
        report = validation.validation(
            source, self.root / "BatchCheck", model, ranges=ranges, **self.options
        )
        self.assertTrue(report["pass"], report)
        self.assertEqual(report["ranges"]["sourceParts"], 3)
        self.assertEqual(report["ranges"]["outputNodes"], 1)
        self.assertLess(report["size"]["delta"], 0)
        for view in report["visual"]["views"]:
            self.assertAlmostEqual(view["silhouetteIoU"], 1.0, places=7)
            self.assertLess(view["diffuseRmse"], 1e-5)
        changed = read_json(ranges)
        changed["Upper"]["first_tri"] = 0
        with self.assertRaisesRegex(ValueError, "range|vertices"):
            validation.delivery_ranges(Model.load(source), Model.load(model), changed)

    def test_gpu_instancing_expansion_native_links_and_reflection(self):
        if not MODERN:
            self.skipTest("pass --modern with GPU delivery")
        source = self.export(
            "mat aqua 228866 .1 .25;box Rail .1 .3 .5 :aqua;array Rail 6 .4 0 0;scale Rail.4 -1 1 1"
        )
        run([ENGINE, "run", source.with_suffix(".forge"), "deliver GPU gpu"], self.root)
        delivered = self.root / "GPU/Model.glb"
        model = Model.load(delivered)
        self.assertEqual(len(model.instances), 5)
        self.assertEqual(model.triangles, 72)
        plan, rebuilt = self.save(model)
        self.assertEqual(plan.snapshot, read(delivered))
        self.assertEqual(plan.journal.count(b"link "), 5)
        self.assertEqual(len(rebuilt.doc["meshes"]), 1)
        self.assertLess(distance(flatten(rebuilt.extent()), flatten(Model.load(source).extent())), 1e-6)
        report = validation.validation(
            source,
            self.root / "GpuCheck",
            delivered,
            ranges=self.root / "GPU/ranges.json",
            **self.options,
        )
        self.assertTrue(report["pass"], report)
        self.assertEqual(report["ranges"]["outputNodes"], 2)
        self.assertEqual(report["ranges"]["measuredNodes"], 6)
        self.assertEqual(report["assets"][1]["expandedGpuInstances"], 5)

    def test_placed_skin_bounds_follow_joint_roots_after_stream_merge(self):
        src = self.root / "Workshop"
        cli.example(src, ENGINE)
        stream.create(src / "Assembly.json", self.root / "Store", ENGINE)
        loaded = stream.load(
            self.root / "Store/Index.json", self.root / "View", names=["Lift"], combine=True
        )
        combined = self.root / "View/Combined.glb"
        expected = loaded["sections"][0]["bounds"]
        self.assertLess(distance(flatten(Model.load(combined).extent()), flatten(expected)), 1e-6)
        out = self.root / "Checked"
        report = validation.validation(combined, out, **self.options)
        self.assertTrue(report["pass"], report)
        for target in ("Reference", "Blender", "Independent", "Returned"):
            result = read_json(out / f"Source/{target}.json")
            arm = next(row for row in result["parts"] if row["name"] == "Lift.Arm")
            self.assertAlmostEqual(arm["positions"]["min"][0], 2.0, places=5)
            self.assertAlmostEqual(arm["positions"]["max"][0], 3.0, places=5)

    def test_animated_textured_and_mirrored_external_round_trips(self):
        for i, path in enumerate(
            (ROOT / "samples/Pip.glb", ROOT / "samples/Parcel/Model.glb", self.export(cli.PROP))
        ):
            with self.subTest(name=path.name):
                result = validation.validation(path, self.root / ("Test" + str(i)), **self.options)
                self.assertTrue(result["pass"], result)
                row = result["assets"][0]
                self.assertEqual(row["validator"]["numWarnings"], 0)
                self.assertEqual(row["validator"]["numErrors"], 0)
                self.assertIn("@gltf-transform/core@4.2.1", row["independent"]["version"])

    def test_real_blender_edit_cage_material_and_topology_conflict(self):
        source = self.root / "WithCage.jolt"
        mesh = next(
            line for line in Plan(tetra()).journal.decode().splitlines() if line.startswith("mesh ")
        )
        mesh = mesh.replace(":Unassigned", ":amber")
        original = "// Retain this exact comment\n" + cli.RIG + mesh + "\nmove Gem 2 0 0\n"
        write(source, original)
        project = self.root / "Bridge"
        info = bridge.checkout(source, project, binary=ENGINE, blender_path=BLENDER, alembic="lift")
        self.assertEqual(info["cages"], 1)
        self.assertEqual(info["bones"], 3)
        self.assertLess(info["alembic"]["maximumBoundsErrorMeters"], 1e-4)
        self.assertTrue((project / "Motion.abc").stat().st_size > 100)
        # This fixed test adapter acts as the artist. No code is taken from a model.
        adapter = """import bpy
from pathlib import Path
scene=bpy.context.scene
base=scene.objects["Base"]
base["jolt_width"]=.62
base.location.x+=.2
shader=next(n for n in base.active_material.node_tree.nodes if n.type=="BSDF_PRINCIPLED")
shader.inputs["Roughness"].default_value=.73
mesh=scene.objects["Gem"].data
for v in mesh.vertices:
    if v.co.y < -.99:
        v.co.y=-1.2
mesh.update()
rig=next(o for o in scene.objects if o.type=="ARMATURE")
bpy.context.view_layer.objects.active=rig
rig.select_set(True)
bpy.ops.object.mode_set(mode="EDIT")
bone=rig.data.edit_bones["Tip"]
bone.head.x+=.05
bone.tail.x+=.05
bpy.ops.object.mode_set(mode="OBJECT")
bpy.ops.wm.save_as_mainfile(filepath=str(Path("Artist.blend").resolve()),copy=True)
mesh.vertices.add(1)
mesh.update()
bpy.ops.wm.save_as_mainfile(filepath=str(Path("Conflict.blend").resolve()),copy=True)
"""
        write(project / "ArtistFixture.py", adapter)
        run(
            [
                executable(BLENDER, "blender"),
                "--background",
                "--factory-startup",
                "--offline-mode",
                "--disable-autoexec",
                "--threads",
                "2",
                project / "Project.blend",
                "--python-exit-code",
                "1",
                "--python",
                project / "ArtistFixture.py",
            ],
            project,
        )
        edited = project / "Artist.blend"
        new = self.root / "Applied"
        report = bridge.merge(project, edited, new, binary=ENGINE, blender_path=BLENDER)
        self.assertTrue(report["pass"], report)
        fields = {c["field"] for c in report["changes"]}
        self.assertTrue(
            {"width", "world transform", "Roughness", "cage point tokens", "joint pivot"} <= fields,
            report,
        )
        body = (new / "Merged/Edited.jolt").read_text()
        self.assertIn("// Retain this exact comment", body)
        self.assertIn("box Base 0.62 .55 .5", body)
        self.assertIn("track lift Hinge", body)
        self.assertIn("joint Tip Hinge", body)
        self.assertIn("mesh Gem", body)
        self.assertEqual(read(source), original.encode())
        other = self.root / "Concurrent.jolt"
        write(other, original.replace("box Base .45", "box Base .72"))
        concurrent = bridge.merge(
            project, edited, self.root / "Concurrent", current=other, binary=ENGINE, blender_path=BLENDER
        )
        self.assertFalse(concurrent["pass"])
        self.assertIn("width", str(concurrent["conflicts"]))
        conflict = self.root / "Review"
        report = bridge.merge(
            project, project / "Conflict.blend", conflict, binary=ENGINE, blender_path=BLENDER
        )
        self.assertFalse(report["pass"])
        self.assertIn("topology changed", str(report["conflicts"]))
        self.assertFalse((conflict / "Merged").exists())
        self.assertEqual(read(conflict / "Edited.blend"), read(project / "Conflict.blend"))
        self.assertEqual(read(conflict / "Current.jolt"), read(source))

    def test_blender_detached_rig_prop_and_native_effect_records(self):
        src = self.root / "Example"
        cli.example(src, ENGINE)
        for stem in ("Rig", "Prop"):
            folder = self.root / stem
            product = game.deliver(
                src / (stem + ".forge"), folder, binary=ENGINE, rehearsal=True, blender_path=BLENDER
            )
            self.assertEqual(product["blender"]["components"], 2)
            self.assertEqual(product["blender"]["armatures"], int(stem == "Rig"))
            self.assertEqual(product["blender"]["effects"], 2 if stem == "Rig" else 0)
            self.assertTrue((folder / "Rehearsal.blend").is_file())

    def test_incorrect_validator_files_are_never_executed(self):
        modules = self.root / "node_modules"
        (modules / "gltf-validator").mkdir(parents=True)
        file = modules / "gltf-validator/index.js"
        write(file, 'require("node:fs").writeFileSync("UNEXPECTED","bad");')
        with self.assertRaisesRegex(ValueError, "unrecognized"):
            validation.independent(Model.load(self.export(cli.PROP)), self.root / "Bad", modules, NODE)
        self.assertFalse((self.root / "Bad/UNEXPECTED").exists())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--engine", default=os.environ.get("JOLTCAD_TEST_BIN") or os.environ.get("JOLTCAD_BIN")
    )
    parser.add_argument("--external", action="store_true", help="include pinned Node and Blender checks")
    parser.add_argument(
        "--modern", action="store_true", help="include current-engine cage and optical commands"
    )
    parser.add_argument("--node-modules", type=Path, default=MODULES)
    parser.add_argument("--blender", default=BLENDER)
    parser.add_argument("--node", default=NODE)
    args, remaining = parser.parse_known_args()
    ENGINE = engine(args.engine)
    BLENDER, NODE, MODULES = args.blender, args.node, args.node_modules.absolute()
    EXTERNAL, MODERN = args.external, args.modern
    if EXTERNAL and not PILLOW:
        parser.error("--external requires Pillow")
    unittest.main(argv=[sys.argv[0], *remaining])
