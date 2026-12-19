"""Native integration, cold and hot design sessions, and an optional pinned guard comparison."""

# ruff: noqa: E402
from __future__ import annotations

import argparse
import copy
from contextlib import closing
import json
from pathlib import Path
import sqlite3
import struct
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
from designflow import checks
from designflow.cli import example
from designflow.graph import SCHEMA, compile_graph, edit, library, migrate
from designflow.images import RGB, decode, delta, strip
from designflow.native import Engine, default_engine
from designflow.session import Session, initialize
from designflow.values import Error, REQUEST_LIMIT, digest, encoded, parse

CLI = ROOT / "scripts" / "designflow.py"
ENGINE = None
GUARD_ORIGINAL_BYTES = 453044
SHOWDOWN_SHA256 = "92b54ab6a923e4180baf264595c3a4c82e7d899ba416483cb501d6414fa92cb4"


def small():
    return {
        "format": "jolt.design/2",
        "units": "mm",
        "seed": 95,
        "params": {
            "w": {"type": "length", "value": "50mm", "min": "15mm", "max": "90mm"},
            "h": {"type": "length", "value": "=w/2 + 5mm"},
            "polish": {"type": "scalar", "value": 0.3, "min": 0, "max": 1},
        },
        "features": {
            "silver": {"kind": "material", "args": {"color": "B4D3DA", "metal": 0.8, "rough": "=polish"}},
            "gold": {"kind": "material", "args": {"color": "D48830"}},
            "case": {"kind": "box", "args": {"size": [150, 12, 85], "bevel": 2}, "mat": "silver"},
            "tile": {
                "kind": "box",
                "args": {"size": ["=w", 9, "=h"], "at": [0, -10, 0], "bevel": 2, "segments": 4},
                "mat": "gold",
            },
            "rivet": {
                "kind": "sphere",
                "label": "polished stud",
                "role": "fixture",
                "args": {"radius": 6, "at": [55, -8, 0], "sides": 12, "rings": 7},
                "mirror": "x",
                "mat": "silver",
            },
        },
        "views": {"front": {"eye": [0, -380, 0], "target": [0, 0, 0], "size": [128, 88], "lens": 63}},
        "limits": {
            "triangles": 1500,
            "notes": ["Keep the plaque visible."],
            "quality": [{"view": "front", "target": "tile", "min_pixels": 200, "min_tris": 32}],
        },
        "lighting": "classic",
    }


def guard_only():
    d = parse(example("guard"))
    d["features"] = {
        k: f for k, f in d["features"].items() if f.get("role") in ("guard", "gem") or f["kind"] == "material"
    }
    del d["features"]["gem"]["light"]
    d["limits"] = {"triangles": 195000}
    d["views"] = {
        "crest": {"eye": [118, -685, 418], "target": [0, 0, 397], "lens": 68, "size": [1100, 580]},
        "spine": {"eye": [232, -190, 534], "target": [62, 0, 388], "lens": 64, "size": [750, 496]},
        "front": {"eye": [0, -744, 397], "target": [0, 0, 397], "lens": 73, "size": [1160, 510]},
    }
    g = compile_graph(d)
    return g, (
        "\n".join(line for key, p in g.products.items() if g.kinds[key] != "material" for line in p.lines)
        + "\n"
    ).encode()


def accessor_bytes(glb):
    n = struct.unpack_from("<I", glb, 12)[0]
    doc = json.loads(glb[20 : 20 + n])
    binary = memoryview(glb)[28 + n :]
    chunks = {}
    for a in doc.get("animations", []):
        for i, sampler in enumerate(a["samplers"]):
            for direction in ("input", "output"):
                accessor = doc["accessors"][sampler[direction]]
                view = doc["bufferViews"][accessor["bufferView"]]
                begin = view.get("byteOffset", 0)
                chunks[a["name"], i, direction] = bytes(binary[begin : begin + view["byteLength"]])
    return chunks


class NativeCase(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix="Designflow test ₪ ")
        self.addCleanup(temp.cleanup)
        self.base = Path(temp.name)
        self.db = self.base / "Model α.jdesign"
        self.engine = Engine(ENGINE)
        self.addCleanup(self.engine.close)

    def start(self, source=None, assets=None):
        self.info = initialize(self.db, source or small(), self.engine, assets or {})
        self.rev = self.info["rev"]
        self.reopen()

    def reopen(self):
        if hasattr(self, "session"):
            self.session.close()
        self.session = Session(self.db, self.engine)
        self.addCleanup(self.session.close)

    def run_request(self, op, **kwargs):
        result = self.session.handle({"op": op, **kwargs})
        self.assertTrue(result["ok"], result)
        return result

    def reject(self, code, op="edit", **kwargs):
        result = self.session.handle({"op": op, **kwargs})
        self.assertFalse(result["ok"], result)
        self.assertEqual(result["error"]["code"], code, result)
        return result["error"]

    def cli(self, *args, ok=True, stdin=None):
        p = subprocess.run(
            [sys.executable, CLI, "--engine", self.engine.binary, *args],
            input=stdin,
            capture_output=True,
            timeout=60,
            cwd=self.base,
        )
        self.assertEqual(p.returncode, 0 if ok else 2, (p.stdout, p.stderr))
        self.assertEqual(p.stderr, b"")
        return json.loads(p.stdout)

    def test_native_cli_artifacts_and_immutable_sources(self):
        source = self.base / "Wire library.json"
        self.cli("example", "library", source)
        initial = source.read_bytes()
        self.cli("example", "guard", source, ok=False)
        created = self.cli("init", self.db, source)
        original = self.db.read_bytes()
        self.cli("init", self.db, source, ok=False)
        self.assertEqual(original, self.db.read_bytes())
        self.assertEqual(self.cli("run", self.db)["rev"], created["rev"])
        for ext in ("jolt", "forge", "glb", "json"):
            out = self.base / ("Assembly." + ext)
            self.cli("export", self.db, out)
            data = out.read_bytes()
            self.assertGreater(len(data), 100)
            self.cli("export", self.db, out, ok=False)
            self.assertEqual(data, out.read_bytes())
        self.assertEqual(initial, source.read_bytes())
        self.assertEqual((self.base / "Assembly.glb").read_bytes()[:4], b"glTF")
        self.assertEqual(json.loads(initial), json.loads((self.base / "Assembly.json").read_bytes()))
        stats = self.engine.call("run", self.base / "Assembly.forge", "stats;check;require 10000")
        self.assertIn("flagged=0", stats)
        self.assertIn("34 objects", stats)
        rerun = self.base / "Rerun.forge"
        self.engine.call("build", rerun, self.base / "Assembly.jolt")
        self.assertEqual(rerun.read_bytes(), (self.base / "Assembly.forge").read_bytes())
        self.cli("preview", self.db, self.base / "Mask.png", "--view", "front", "--mask", "Wire")
        self.assertGreater(len((self.base / "Mask.png").read_bytes()), 100)
        self.cli("run", self.db, "-", stdin=b'{"op":"status","op":"undo"}', ok=False)
        self.cli("run", self.db, "-", stdin=b" " * (REQUEST_LIMIT + 2), ok=False)
        self.cli("run", self.db, '{"op":"export","format":"jolt","file":"bad.jolt"}', ok=False)
        self.assertFalse((self.base / "bad.jolt").exists())

    def test_units_expressions_cycles_and_non_execution(self):
        d = small()
        d["params"].update(
            w={"type": "length", "value": "=2inch"},
            angle={"type": "angle", "value": "=pi*rad/2"},
            bend={"type": "scalar", "value": "=sin(angle)"},
            delay={"type": "time", "value": "=350ms + .15s"},
            copies={"type": "count", "value": "=round(w/10mm)"},
            scaled={"type": "length", "value": "=mix(w, 6cm, .5)"},
        )
        g = compile_graph(d)
        self.assertAlmostEqual(g.params["w"].v, 0.0508)
        self.assertAlmostEqual(g.params["bend"].v, 1.0)
        self.assertEqual(g.params["copies"].v, 5)
        self.assertAlmostEqual(g.params["delay"].v, 0.5)
        self.assertAlmostEqual(g.params["scaled"].v, 0.0554)
        sentinel = self.base / "must-not-exist"
        for text in (
            "=w",
            "=h",
            "=99deg+3mm",
            "=1/0",
            "=1e1000",
            "=2**8",
            "=1.__class__",
            "=abs()",
            "=-True",
            "=1cm/3s",
            "=w[0]",
            "=" + "1+" * 100 + "1",
            f"=__import__('pathlib').Path({str(sentinel)!r}).touch()",
        ):
            with self.subTest(text=text), self.assertRaises(Error):
                compile_graph(edit(d, {"set": {"w": text}}))
        for feature in (
            {"mat": "gold;delete *"},
            {"mods": [["delete", "*"]]},
            {"args": {"size": [1, "2;clear", 3]}},
            {"mods": [["shade", "1\nexport a.glb"]]},
        ):
            with self.assertRaises(Error):
                compile_graph(edit(d, {"features": {"tile": feature}}))
        d["features"]["tile"]["after"] = ["case"]
        d["features"]["case"]["after"] = ["tile"]
        with self.assertRaisesRegex(Error, "cycle"):
            compile_graph(d)
        for bad in (b'{"n":NaN}', b'{"n":1e999}', b'{"a":0,"a":1}', b"[" * 100 + b"]" * 100):
            with self.assertRaises(Error):
                parse(bad)
        self.assertFalse(sentinel.exists())

    def test_library_pins_determinism_fields_and_bounds(self):
        d = parse(example("library"))
        a, b = compile_graph(d), compile_graph(parse(encoded(d)))
        self.assertEqual(a.source, b.source)
        self.assertEqual(sum(x.startswith("tube ") for p in a.products.values() for x in p.lines), 21)
        self.assertEqual([a.features[x]["kind"] for x in ("Wire", "Grille", "Vein")], ["Fine@2"] * 3)
        self.assertEqual(a.doc["recipes"]["Fine@2"]["base"], "Arc@1")
        self.assertEqual(len(a.products["stitches"].materials), 18)
        self.assertNotEqual(a.products["seeds"].lines[0].split()[2], a.products["seeds"].lines[6].split()[2])
        variant = compile_graph({**d, "seed": 312})
        self.assertEqual(checks.changed_ids(a, variant), ["seeds"])
        self.assertEqual(self.engine.audit(a)["triangles"], 3376)
        corrupt = copy.deepcopy(d)
        corrupt["recipes"]["Arc@1"]["args"]["sides"] = 8
        with self.assertRaisesRegex(Error, "digest"):
            compile_graph(corrupt)
        library(corrupt["recipes"], seal=True)
        self.assertNotEqual(corrupt["recipes"]["Fine@2"]["sha256"], d["recipes"]["Fine@2"]["sha256"])
        cycle = {"X@1": {"base": "X@1", "inputs": {}, "args": {}}}
        with self.assertRaisesRegex(Error, "cycle"):
            library(cycle, seal=True)
        for edit_key, update in (("Wire", {"width": "20deg"}), ("stitches", {"copies": 99999})):
            with self.assertRaises(Error):
                compile_graph(edit(d, {"features": {edit_key: {"args": update}}}))
        source = self.base / "data.json"
        source.write_bytes(encoded(corrupt))
        self.cli("seal", source, self.base / "pinned.json")
        self.assertEqual(parse((self.base / "pinned.json").read_bytes()), corrupt)
        all_recipes = self.base / "library.json"
        all_recipes.write_bytes(encoded({"recipes": d.pop("recipes")}))
        bare = self.base / "bare.json"
        bare.write_bytes(encoded(d))
        self.cli("init", self.db, bare, "--library", all_recipes)
        all_recipes.unlink()
        self.assertTrue(self.cli("run", self.db, '{"op":"verify"}')["checked"])

    def test_guard_native_budget_and_local_recompute(self):
        isolated, commands = guard_only()
        self.assertLessEqual(len(commands), GUARD_ORIGINAL_BYTES // 4)
        self.assertLessEqual(len(isolated.source), GUARD_ORIGINAL_BYTES // 4)
        self.assertLessEqual(len(example("guard")), GUARD_ORIGINAL_BYTES // 4)
        self.assertGreater(self.engine.audit(isolated)["triangles"], 60000)
        self.start(parse(example("guard")))
        old = self.session.graph(self.rev)
        result = self.run_request("edit", rev=self.rev, changes={"set": {"width": "294.8mm"}})
        new = self.session.graph(result["rev"])
        self.assertIn("gem", result["changed"])
        self.assertEqual(new.source, compile_graph(parse(encoded(new.doc))).source)
        old_parts = self.engine.audit(old)["parts"]
        new_parts = self.engine.audit(new)["parts"]
        for key in ("blade", "grip", "inscription", "rune", "pulse"):
            self.assertIs(old.products[key], new.products[key])
            self.assertNotIn(key, result["rebuilt"])
        for name in ("blade", "grip", "rune"):
            self.assertEqual(old_parts[name], new_parts[name])
        for k in ("hawk", "gem", "stem", "lip", "wing0", "wing5", "lace1"):
            self.assertIn(k, result["rebuilt"])
            self.assertNotEqual(old.products[k].source_hash, new.products[k].source_hash)
            a, b = [max(parts[n]["bounds"][1][0] for n in old.names(k)) for parts in (old_parts, new_parts)]
            self.assertAlmostEqual(b / a, 1.1, delta=0.012)
        track = accessor_bytes(self.engine.build(old, "glb"))
        self.assertTrue(track)
        self.assertEqual(track, accessor_bytes(self.engine.build(new, "glb")))
        self.reopen()
        ctx = self.run_request("context")
        self.assertEqual(ctx["limits"]["dimensions"][0]["value"], "913mm")
        self.assertIn("Flight@1", ctx["recipes"])
        cold = self.run_request("edit", rev=result["rev"], only=["gem"], changes={"set": {"stone": "39mm"}})
        self.assertEqual(cold["rebuilt"], ["gem"])
        self.assertEqual(cold["changed"], ["gem"])

    def test_selection_mask_exact_names_tokens_and_ambiguity(self):
        self.start(parse(example("guard")))
        query = "the polished outer lip on the left guard"
        answer = self.run_request("resolve", query=query)
        self.assertFalse(answer["ambiguous"])
        choice = answer["items"][0]
        self.assertEqual(choice["kind"], "curve")
        self.assertEqual(choice["names"], ["lip.X", "lip.X.Y"])
        self.assertEqual(choice["score"], 1)
        self.assertTrue(self.run_request("resolve", query="polished outer lip")["ambiguous"])
        exact = self.run_request("resolve", query="right front polished outer lip")
        self.assertEqual(exact["items"][0]["names"], ["lip"])
        mask = self.run_request("preview", view="front", mask=["@lip.X", "@lip.X.Y"])
        self.assertGreater(mask["visible_pixels"], 100)
        rgb = decode(self.session.artifact[1])
        self.assertLessEqual(rgb.w, 320)
        self.assertGreater(sum(rgb.data[i] > rgb.data[i + 1] for i in range(0, len(rgb.data), 3)), 60)
        action = dict(query=query, token=choice["token"], patch={"mat": "Gilt"})
        self.reject("selection", "apply", rev=self.rev, names=["lip"], **action)
        ok = self.run_request("apply", rev=self.rev, names=choice["names"], **action)
        diff = self.run_request("diff", other=self.rev)
        self.assertEqual([s["name"] for s in diff["items"]], choice["names"])
        self.reject("selection", "apply", rev=ok["rev"], names=choice["names"], **action)
        self.reject("stale", "apply", rev=self.rev, names=choice["names"], **action)
        renamed = self.run_request(
            "edit", rev=ok["rev"], changes={"features": {"lip": {"label": "Quillon trim"}}}
        )
        self.assertEqual(renamed["changed"], [])
        self.assertEqual(renamed["rebuilt"], [])
        self.assertEqual(self.run_request("resolve", query="left quillon trim")["items"][0]["id"], "lip")
        self.reject("schema", rev=renamed["rev"], changes={"features": {"lip": {"id": "renamed"}}})

    def test_geometry_locks_and_indirect_spill(self):
        self.start(parse(example("guard")))
        cases = [
            ({"set": {"body": "900mm"}}, "locked"),
            ({"features": {"blade": {"mods": [["uv", 2, 1]]}}}, "locked"),
            ({"features": {"Steel": {"args": {"color": "FF0000"}}}}, "locked"),
            ({"features": {"pulse": {"args": {"origin": [0, -8, 517]}}}}, "locked"),
            ({"features": {"inscription": {"args": {"duration": 2}}}}, "locked"),
        ]
        for patch, code in cases:
            self.reject(code, rev=self.rev, changes=patch)
        self.reject("scope", rev=self.rev, only=["gem"], changes={"set": {"width": "294.8mm"}})
        self.reject(
            "scope", rev=self.rev, only=["gem"], changes={"features": {"Gilt": {"args": {"color": "00FF00"}}}}
        )
        answer = self.run_request(
            "edit",
            rev=self.rev,
            only=["gem"],
            review=[{"view": "front", "role": "guard"}],
            changes={"set": {"blue": "BB33BB", "power": 5}},
        )
        self.assertGreater(answer["views"]["front"]["outside"]["pixels"], 1000)
        self.assertGreater(answer["views"]["front"]["inside_pixels"], 0)
        self.assertGreater(answer["views"]["front"]["outside_on"]["pixels"], 100)
        self.assertEqual(answer["views"]["front"]["direct_counts"]["geometry"], 0)
        self.assertEqual(answer["views"]["front"]["emitters"], ["gem"])
        diff = self.run_request("diff", other=self.rev)
        self.assertTrue(
            all(n["name"].startswith("gem.") and n["channels"] == ["materials"] for n in diff["items"])
        )
        self.assertTrue(diff["total"])
        preview = self.run_request("preview", view="front", compare=self.rev)
        self.assertEqual(preview["size"], [1280, 160])
        crop = self.run_request("preview", view="front", compare=self.rev, crop=[180, 60, 120, 120])
        self.assertEqual(crop["size"], [480, 120])
        self.reject("schema", "preview", view="front", crop=[400, 50, 200, 10])

    def test_modifier_order_suppression_and_native_primitives(self):
        doc = small()
        f = doc["features"]
        f["study"] = {
            "kind": "box",
            "args": {"size": [8, 10, 12]},
            "mods": [["at", 0, 0, 3], ["move", 0, 0, 8], ["shade", 42]],
        }
        for k, args in {
            "cone": {"radius": 4, "top": 3, "depth": 6},
            "cylinder": {"radius": 4, "depth": 6},
            "torus": {"radius": 8, "tube": 2},
            "leaf": {"length": 21, "width": 3, "fold": 1, "arc": 2},
            "extrude": {"depth": 5, "outline": [[0, 0], [8, 1], [3, 5]]},
        }.items():
            f[k] = {"kind": k, "args": args}
        doc["limits"]["triangles"] = 10000
        self.start(doc)
        prev = self.session.graph(self.rev)
        change = {"features": {"study": {"mods": [["move", 0, 0, 8], ["at", 0, 0, 3], ["shade", 42]]}}}
        edited = self.run_request("edit", rev=self.rev, changes=change)
        a, b = (
            self.engine.audit(g)["parts"]["study"]["bounds"][1][2]
            for g in (prev, self.session.graph(edited["rev"]))
        )
        self.assertAlmostEqual(a - b, 0.008, places=6)
        suppressed = self.run_request(
            "edit", rev=edited["rev"], changes={"features": {"study": {"suppressed": True}}}
        )
        self.assertNotIn("study", self.session.graph(suppressed["rev"]).owners)
        self.reject("suppressed", rev=suppressed["rev"], changes={"features": {"gold": {"suppressed": True}}})
        restored = self.run_request(
            "edit", rev=suppressed["rev"], changes={"features": {"study": {"suppressed": False}}}
        )
        self.assertEqual(self.session.graph(edited["rev"]).source, self.session.graph(restored["rev"]).source)

    def test_reference_storage_masks_bounds_and_real_uv_seams(self):
        d = small()
        g = compile_graph(d)
        reference = self.engine.render(g, "front")
        picked = self.engine.mask(g, "front", ["tile"])
        stencil = RGB(reference.w, reference.h, b"".join(b"\xff" * 3 if x else b"\0" * 3 for x in picked))
        selected = {"card": reference.png(), "protected": stencil.png()}
        d["limits"].update(
            references={"card": {"view": "front", "note": "Approved card"}, "protected": {"view": "front"}},
            masks=[{"image": "protected", "mode": "direct"}],
            locks={"seams": ["case"]},
            keep_out=[{"id": "east", "min": [90, -20, -5], "max": [120, 20, 5]}],
        )
        d["limits"]["quality"].append({"view": "front", "reference": "card", "max_rgb": 40})
        source = self.base / "Graph.json"
        source.write_bytes(encoded(d))
        paths = [(self.base / f"{name}.png") for name in selected]
        for p in paths:
            p.write_bytes(selected[p.stem])
        result = self.cli(
            "init", self.db, source, "--asset", f"card={paths[0]}", "--asset", f"protected={paths[1]}"
        )
        rev = result["rev"]
        for p in paths:
            p.unlink()
        source.unlink()
        self.reopen()
        self.assertEqual(
            self.run_request("context")["limits"]["references"]["card"]["sha256"], digest(selected["card"])
        )
        self.run_request("export", format="png", asset="protected")
        self.assertEqual(self.session.artifact[1], selected["protected"])
        fail = self.reject("mask", rev=rev, changes={"set": {"w": "40mm"}})
        self.assertGreater(fail["pixels"], 0)
        self.assertEqual(
            self.reject("locked", rev=rev, changes={"features": {"case": {"mods": [["move", 1, 0, 0]]}}})[
                "channel"
            ],
            "seam locations",
        )
        self.reject("keep_out", rev=rev, changes={"features": {"rivet": {"args": {"at": [101, -8, 0]}}}})
        edit_result = self.run_request(
            "edit", rev=rev, changes={"features": {"rivet": {"args": {"radius": 6.5}}}}
        )
        self.assertEqual(edit_result["changed"], ["rivet"])
        self.run_request("verify")
        with closing(sqlite3.connect(self.db)) as con, con:
            con.execute("UPDATE assets SET data=? WHERE name='protected'", (selected["card"],))
        self.reject("reference", "verify")

    def test_appearance_mask_baseline_and_dimension_limits(self):
        d = small()
        d["limits"].update(
            references={"mask": {"view": "front"}},
            masks=[{"image": "mask", "threshold": 0, "mode": "appearance"}],
            dimensions=[{"target": "case", "axis": "x", "value": "15cm", "tolerance": "0.01mm"}],
        )
        img = RGB(128, 88, b"\xff" * (128 * 88 * 3)).png()
        self.start(d, {"mask": img})
        self.reject("mask", rev=self.rev, changes={"features": {"gold": {"args": {"color": "FF00FF"}}}})
        self.reject(
            "dimension", rev=self.rev, changes={"features": {"case": {"args": {"size": [156, 12, 85]}}}}
        )
        self.assertEqual(self.run_request("status")["rev"], self.rev)
        with self.assertRaises(Error):
            initialize(self.base / "bad.db", d, self.engine, {"mask": b"fake bytes"})
        damaged = img[:-6] + b"123456"
        with self.assertRaises(Error):
            decode(damaged)

    def test_proposal_hard_gates_and_local_repair(self):
        self.start()

        def update(key, args):
            return {"features": {key: {"args": args}}}

        bad = update("tile", {"bevel": 30, "segments": 2})
        bad["features"]["rivet"] = {"args": {"sides": 10}}
        options = [
            {"name": "hidden", "changes": {"features": {"rivet": {"suppressed": True}}}},
            {"name": "moved", "changes": update("tile", {"at": [400, 0, 0], "segments": 1})},
            {"name": "camera", "changes": {"views": {"front": {"lens": 4}}}},
            {"name": "weak", "changes": {"limits": {"quality": []}}},
            {"name": "coarse", "changes": update("tile", {"bevel": 0})},
            {"name": "fine", "changes": update("tile", {"segments": 3})},
            {"name": "counterfeit", "changes": bad, "repairs": [update("rivet", {"sides": 4})]},
            {"name": "repair", "changes": bad, "repairs": [update("tile", {"bevel": 1})]},
        ]
        result = self.run_request("propose", rev=self.rev, options=options, goal="triangles")
        self.assertEqual(result["winner"], "repair")
        codes = [a["failure"]["code"] for a in result["options"] if "failure" in a]
        self.assertEqual(codes[:5], ["hidden", "quality", "schema", "schema", "quality"])
        self.assertIn("repair", codes)
        last = result["options"][-1]
        self.assertEqual(last["regenerated"], ["tile"])
        self.assertEqual(last["changed"], ["rivet", "tile"])
        self.assertIn("front", last["views"])
        self.assertEqual(self.run_request("status")["rev"], self.rev)
        self.reopen()
        self.run_request("preview", view="front", token=result["token"], compare=self.rev)
        self.reject("draft", "accept", rev=self.rev, token="0" * 32)
        accepted = self.run_request("accept", rev=self.rev, token=result["token"])
        self.assertLess(accepted["triangles"], self.info["triangles"])
        self.reject("stale", "accept", rev=accepted["rev"], token=result["token"])
        self.assertEqual(self.run_request("inspect", id="rivet")["definition"]["args"]["sides"], 10)
        self.reject("schema", "propose", rev=accepted["rev"], retries=3, options=options)
        unresolved = self.run_request("propose", rev=accepted["rev"], retries=0, options=options[:5])
        self.assertIsNone(unresolved["winner"])
        self.assertIn("quality", unresolved["unresolved"])
        self.assertNotIn("token", unresolved)

    def test_native_validation_budget_and_approved_view_baseline(self):
        d = small()
        d["limits"]["quality"].append({"view": "front", "max_changed": 0})
        self.start(d)
        self.reject("budget", rev=self.rev, changes={"features": {"tile": {"args": {"segments": 16}}}})
        native = self.reject("native", rev=self.rev, changes={"features": {"rivet": {"args": {"radius": 0}}}})
        self.assertEqual(native["feature"], "rivet")
        self.assertIn("command", native)
        self.reject("quality", rev=self.rev, changes={"set": {"w": "42mm"}})
        rejected = self.run_request(
            "propose",
            rev=self.rev,
            options=[
                {
                    "name": "bad",
                    "changes": {"set": {"w": "500mm"}},
                    "repairs": [{"set": {"w": "44mm"}}, {"set": {"w": "43mm"}}],
                }
            ],
            retries=1,
        )
        self.assertEqual(len(rejected["options"]), 2)
        self.assertEqual(self.run_request("status")["rev"], self.rev)

    def test_winner_as_isolated_branch_and_batch_cas(self):
        self.start()
        result = self.run_request(
            "propose",
            rev=self.rev,
            only=["tile"],
            keep="Thin",
            options=[{"name": "smaller", "changes": {"set": {"w": "43mm"}}}],
        )
        self.assertEqual(result["kept"]["branch"], "Thin")
        self.assertEqual(self.run_request("status")["rev"], self.rev)
        self.assertEqual(self.run_request("inspect", branch="Thin", id="w")["definition"]["value"], "43mm")
        bad = self.session.handle(
            {
                "op": "batch",
                "requests": [
                    {"op": "status"},
                    {"op": "edit", "rev": "$prev", "changes": {"set": {"w": "41mm"}}},
                    {"op": "edit", "rev": self.rev, "changes": {"set": {"w": "50mm"}}},
                ],
            }
        )
        self.assertFalse(bad["ok"])
        self.assertEqual(bad["stopped"], 2)
        self.assertEqual(bad["error"]["code"], "stale")
        self.assertEqual(len(bad["completed"]), 2)
        rev = self.run_request("status")["rev"]
        self.reject("range", rev=rev, steps=[{"set": {"w": "40mm"}}, {"set": {"polish": 2}}])
        self.assertEqual(self.run_request("status")["rev"], rev)
        self.reject("schema", "edit", changes={"set": {"w": "20mm"}})

    def test_checkpoint_merge_conflict_redo_restore_and_small_history(self):
        self.start()
        self.run_request("checkpoint", rev=self.rev, name="signed", approved=True)
        self.run_request("branch", rev=self.rev, name="colour")
        self.run_request("branch", rev=self.rev, name="competing")
        wide = self.run_request("edit", rev=self.rev, changes={"set": {"w": "60mm"}})
        other = self.run_request("edit", branch="colour", rev=self.rev, changes={"set": {"polish": 0.6}})
        self.run_request("edit", branch="competing", rev=self.rev, changes={"set": {"w": "54mm"}})
        diff = self.run_request("diff", other="colour", view="front", limit=1)
        self.assertEqual(set(diff["parameters"]), {"w", "polish"})
        self.assertEqual(diff["next"], 1)
        self.assertGreater(diff["view"]["pixels"], 0)
        collision = self.reject("conflict", "merge", rev=wide["rev"], other="competing")
        self.assertEqual(collision["conflicts"], [{"field": "params", "id": "w"}])
        merged = self.run_request("merge", rev=wide["rev"], other="colour")
        self.assertEqual(self.run_request("context")["params"]["polish"]["value"], 0.6)
        self.assertEqual(self.run_request("context")["params"]["w"]["value"], "60mm")
        undo = self.run_request("undo", rev=merged["rev"])
        self.reopen()
        self.assertEqual(self.run_request("diff", other=wide["rev"])["total"], 0)
        redo = self.run_request("redo", rev=undo["rev"])
        self.assertEqual(self.run_request("diff", other=merged["rev"])["total"], 0)
        restored = self.run_request("restore", other="signed", rev=redo["rev"])
        self.assertNotEqual(restored["rev"], self.rev)
        self.assertEqual(self.run_request("diff", other="signed")["total"], 0)
        refs = self.run_request("refs")
        self.assertTrue(refs["checkpoints"]["signed"]["approved"])
        self.assertEqual(refs["branches"]["colour"], other["rev"])
        history = self.run_request("history", limit=16)["items"]
        self.assertEqual([r["kind"] for r in history], ["restore", "redo", "undo", "merge", "edit", "init"])
        self.assertGreater(history[-1]["stored_bytes"], 4 * history[-2]["stored_bytes"])
        self.assertEqual(history[0]["geometry"], history[-1]["geometry"])
        self.assertNotEqual(history[2]["materials"], history[1]["materials"])
        self.assertEqual(self.run_request("status", at=merged["rev"])["rev"], merged["rev"])
        self.reject("exists", "branch", rev=restored["rev"], name="signed")
        self.reject("history", "redo", rev=restored["rev"])

    def test_two_writers_periodic_keyframe_and_damaged_history(self):
        self.start()
        stale = Session(self.db, self.engine)
        self.addCleanup(stale.close)
        rev = self.rev
        for i in range(35):
            rev = self.run_request("edit", rev=rev, changes={"features": {"tile": {"label": f"Tile {i}"}}})[
                "rev"
            ]
        with self.assertRaisesRegex(Error, "branch head changed"):
            stale.dispatch({"op": "edit", "rev": self.rev, "changes": {"set": {"w": "45mm"}}})
        self.reopen()
        self.assertEqual(self.run_request("inspect", id="tile")["definition"]["label"], "Tile 34")
        history = self.run_request("history", limit=8)["items"]
        self.assertTrue(history[3]["full"])
        self.assertFalse(history[0]["full"])
        with closing(sqlite3.connect(self.db)) as con, con:
            con.execute("UPDATE revisions SET payload=x'00' WHERE id=?", (rev,))
        self.reopen()
        self.reject("data", "status")

    def test_recover_uncommitted_crash_and_import_v1(self):
        d = small()
        legacy = {
            "format": "jolt.design/1",
            "units": "mm",
            "budget": d["limits"]["triangles"],
            "parameters": [{"id": n, **p} for n, p in d["params"].items()],
            "parts": [{"id": n, **f} for n, f in d["features"].items()],
            "cameras": d["views"],
        }
        legacy["parts"][0]["name"] = "Brushed silver"
        self.assertEqual(migrate(legacy)["features"]["silver"]["label"], "Brushed silver")
        source = self.base / "First format.json"
        data = encoded(legacy)
        source.write_bytes(data)
        rev = self.cli("init", self.db, source)["rev"]
        self.assertEqual(source.read_bytes(), data)
        # Force dirty pages onto disk, then terminate a separate writer without COMMIT.
        child = """
import sys
sys.path.insert(0, sys.argv[1])
from designflow.store import Store
db = Store(sys.argv[2])
db.conn.execute("PRAGMA cache_size=1")
with db.transaction():
    db.conn.execute("UPDATE branches SET head='interrupted'")
    db.conn.execute("INSERT INTO assets VALUES('temporary',zeroblob(3000000))")
    db.conn.execute("UPDATE revisions SET payload=x'00'")
    print('uncommitted',flush=True)
    sys.stdin.buffer.read(1)
"""
        with subprocess.Popen(
            [sys.executable, "-c", child, str(ROOT / "scripts"), self.db],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        ) as proc:
            try:
                self.assertEqual(proc.stdout.readline().strip(), b"uncommitted")
                self.assertTrue(Path(str(self.db) + "-journal").is_file())
            finally:
                proc.kill()
                proc.wait(timeout=10)
        self.reopen()
        self.assertEqual(self.run_request("verify")["rev"], rev)
        self.assertEqual(self.session.store.conn.execute("SELECT count(*) FROM assets").fetchone()[0], 0)
        self.run_request("edit", rev=rev, changes={"set": {"w": "48mm"}})

    def test_hot_transport_usage_cache_and_artifacts(self):
        self.start()
        folder = self.base / "review"
        usage = {"input_tokens": 120, "output_tokens": 18, "image_tokens": 47, "setup_tokens": 980}
        requests = [
            {"op": "status", "usage": usage},
            {"op": "edit", "rev": self.rev, "changes": {"set": {"w": "43mm"}}},
            {"op": "preview", "view": "front", "compare": self.rev},
            {"op": "preview", "view": "front", "compare": self.rev},
            {"op": "metrics"},
            {"op": "edit", "rev": self.rev, "changes": {"set": {"w": "48mm"}}},
            {"op": "export", "format": "../overwrite"},
            {"op": "verify"},
        ]
        data = b"".join(encoded(r) + b"\n" for r in requests)
        p = subprocess.run(
            [sys.executable, CLI, "--engine", self.engine.binary, "serve", self.db, "--out-dir", folder],
            input=data,
            capture_output=True,
            timeout=35,
        )
        self.assertEqual((p.returncode, p.stderr), (0, b""))
        replies = [json.loads(line) for line in p.stdout.splitlines()]
        self.assertEqual(len(replies), len(requests))
        self.assertEqual((folder / "0003.png").read_bytes(), (folder / "0004.png").read_bytes())
        self.assertEqual(replies[5]["error"]["code"], "stale")
        self.assertFalse(replies[6]["ok"])
        self.assertTrue(replies[7]["checked"])
        metrics = replies[4]
        self.assertEqual(metrics["provider"], usage)
        self.assertGreater(metrics["cache_hits"], 2)
        self.assertEqual(metrics["round_trips"], 5)
        self.assertEqual(metrics["accepted"], [replies[1]["rev"]])
        self.assertEqual(metrics["image_pixels"], 2 * 128 * 88 * 4)
        self.assertGreater(metrics["setup"]["schema_bytes"], 100)
        self.assertGreater(metrics["setup"]["helper_bytes"], 100)
        self.assertIsNone(self.run_request("metrics")["provider"])
        self.assertEqual(len(list(folder.glob("*"))), 2)

    def test_selection_survives_refit_but_not_side_swap_or_reindex(self):
        d = small()
        d["features"]["seeds"] = {
            "kind": "ornament",
            "label": "braid",
            "args": {"path": [[20, -10, 26], [60, -10, 26]], "radius": 2.5, "count": 3},
        }
        self.start(d)

        def apply(q, rev):
            c = self.run_request("resolve", query=q)["items"][0]
            return self.run_request(
                "apply", rev=rev, query=q, names=c["names"], token=c["token"], patch={"mat": "gold"}
            )["rev"]

        r = apply("left polished stud", self.rev)
        r = self.run_request("edit", rev=r, changes={"features": {"rivet": {"args": {"at": [46, -8, 0]}}}})[
            "rev"
        ]
        self.reject("selection", rev=r, changes={"features": {"rivet": {"args": {"at": [-46, -8, 0]}}}})
        r = apply("braid", r)
        self.reject("selection", rev=r, changes={"features": {"seeds": {"args": {"count": 4}}}})
        self.reject(
            "schema", rev=r, changes={"features": {"rivet": {"overrides": {"rivet.X": {"anchor": "no"}}}}}
        )
        released = self.run_request(
            "edit",
            rev=r,
            changes={"features": {"rivet": {"args": {"at": [-46, -8, 0]}, "overrides": {"rivet.X": None}}}},
        )
        self.assertIn("rivet", released["changed"])

    def test_sweep_automatic_repair_and_occlusion_guard(self):
        self.start()
        result = self.run_request(
            "propose",
            rev=self.rev,
            only=["tile"],
            retries=1,
            auto_repair=True,
            sweep={"param": "w", "from": "5mm", "to": "71mm", "steps": 3},
        )
        self.assertEqual(len(result["options"]), 4)
        self.assertEqual(result["options"][0]["failure"]["code"], "range")
        self.assertEqual(result["options"][1]["patch"]["set"]["w"], "15mm")
        self.assertIn(result["winner"], ["draft1", "draft2", "draft3"])
        alternative = self.run_request(
            "propose",
            rev=self.rev,
            auto_repair=True,
            options=[{"name": "reduce", "changes": {"features": {"tile": {"args": {"bevel": 8}}}}}],
        )
        self.assertEqual(alternative["winner"], "reduce")
        self.assertEqual(alternative["options"][1]["attempt"], 2)
        hidden = self.run_request(
            "propose",
            rev=self.rev,
            goal="triangles",
            options=[
                {
                    "name": "occluded",
                    "changes": {"features": {"rivet": {"args": {"at": [55, 20, 0], "sides": 6}}}},
                }
            ],
        )
        self.assertEqual(hidden["unresolved"], ["hidden"])
        self.assertIsNone(hidden["winner"])

    def test_semantic_merge_conflict_across_different_inputs(self):
        self.start()
        self.run_request("branch", name="other", rev=self.rev)
        changed = self.run_request("edit", rev=self.rev, changes={"set": {"w": "60mm"}})
        self.run_request("edit", branch="other", rev=self.rev, changes={"set": {"h": "20mm"}})
        failed = self.reject("conflict", "merge", rev=changed["rev"], other="other")
        self.assertEqual(failed["affected"], ["tile"])

    def test_native_patch_is_stale_safe_and_matches_full_export(self):
        self.start(parse(example("guard")))
        base_file = self.base / "Before.forge"
        self.cli("export", self.db, base_file)
        edited = self.run_request(
            "edit", rev=self.rev, only=["gem"], changes={"set": {"blue": "FC7766", "power": 2.6}}
        )
        patch = self.base / "Update.jolt"
        report = self.cli("export", self.db, patch, "--base", self.rev)
        self.assertLess(report["bytes"], 150)
        self.assertEqual(report["verified"], ["glb", "front", "profile", "quarter"])
        self.assertNotIn(b"delete ", patch.read_bytes())
        self.engine.call("run", base_file, "--rev", report["native_rev"], "-", stdin=patch.read_bytes())
        with self.assertRaises(Error):
            self.engine.call("run", base_file, "--rev", report["native_rev"], "-", stdin=patch.read_bytes())
        changed = self.run_request(
            "edit", rev=edited["rev"], only=["gem"], changes={"set": {"stone": "38mm"}}
        )
        self.run_request("export", format="jolt", base=edited["rev"])
        data = self.session.artifact[1]
        self.assertIn(b"delete gem.", data)
        self.assertNotIn(b"blade", data)
        self.run_request("edit", rev=changed["rev"], changes={"set": {"width": "294.8mm"}})
        self.reject("snapshot", "export", format="jolt", base=changed["rev"])

    def test_concurrent_clients_do_not_overwrite_each_other(self):
        self.start()
        calls = []
        try:
            for width in ("41mm", "49mm"):
                request = {"op": "edit", "rev": self.rev, "changes": {"set": {"w": width}}}
                calls.append(
                    subprocess.Popen(
                        [
                            sys.executable,
                            "-I",
                            CLI,
                            "--engine",
                            self.engine.binary,
                            "run",
                            self.db,
                            json.dumps(request),
                        ],
                        cwd=self.base,
                        stdout=subprocess.PIPE,
                        stderr=subprocess.PIPE,
                    )
                )
            results = []
            for call in calls:
                stdout, stderr = call.communicate(timeout=25)
                self.assertFalse(stderr)
                results.append(json.loads(stdout))
        finally:
            for call in calls:
                if call.poll() is None:
                    call.kill()
                    call.wait(timeout=5)
        self.assertEqual(sorted(p.returncode for p in calls), [0, 2])
        winner, loser = sorted(results, key=lambda x: not x["ok"])
        self.assertEqual(loser["error"]["code"], "stale")
        self.assertEqual(loser["error"]["actual"], winner["rev"])
        self.assertEqual(len(self.run_request("history")["items"]), 2)

    def test_fail_closed_on_executables_unsafe_paths_and_unbounded_inputs(self):
        trap = self.base / "joltcad"
        trap.write_text("#!/bin/sh\nexit 9\n")
        trap.chmod(0o755)
        with self.assertRaisesRegex(Error, "compiled native"):
            Engine(trap)
        forged = self.base / "bad.jdesign"
        forged.write_bytes(b"do not touch")
        self.cli("run", forged, ok=False)
        self.assertEqual(forged.read_bytes(), b"do not touch")
        self.start()
        self.reject("schema", rev=self.rev, only=None, changes={"set": {"w": "48mm"}})
        self.reject("schema", "batch", requests=[{"op": "status"}] * 17)
        self.reject("schema", "status", usage={"input_tokens": 154})
        self.reject("schema", "preview", view="front", role="guard")
        self.reject("schema", "export", format="jolt", base="../untrusted")
        self.assertEqual(self.run_request("status")["rev"], self.rev)
        self.engine.calls_left = 0
        with self.assertRaisesRegex(Error, "native work limit"):
            self.engine.call("--version")


def benchmark(reference, folder, ranks=None):
    """Opt-in. The only external command text accepted here is pinned to the local audit fixture."""
    source = reference.read_bytes()
    if digest(source) != SHOWDOWN_SHA256:
        raise SystemExit("Expected the original Hrimfalk Showdown source.jolt (content hash mismatch).")
    old_lines = [
        line
        for line in source.splitlines(keepends=True)
        if line.split()[1].split(b".")[0] in (b"Guard", b"Pinion", b"Arabesque", b"Crown", b"Aegis")
    ]
    old = b"".join(old_lines)
    g, new = guard_only()
    if len(old) != GUARD_ORIGINAL_BYTES or len(new) > len(old) // 4:
        raise SystemExit("Command size target missed")
    folder.mkdir()
    base = copy.copy(g)
    base.source = (
        b"".join(line for line in source.splitlines(keepends=True) if line.startswith(b"mat "))
        + old
        + ("\n".join(g.cameras.values()) + "\nlighting classic\nrequire 195000\n").encode()
    )
    base.owners = {}
    for line in old.decode().splitlines():
        w = line.split()
        if w[0] in ("sphere", "loft", "mesh", "tube", "mirror"):
            base.owners[w[2] if w[0] == "mirror" else w[1]] = w[1]
    eng = Engine(ENGINE)
    try:
        setup = [CLI] + sorted((ROOT / "scripts" / "designflow").glob("*.py"))
        samples = {
            "old": old,
            "native": new,
            "recipe": example("guard"),
            "schema": encoded(SCHEMA),
            "helpers": b"".join(p.read_bytes() for p in setup),
        }
        report = {
            "source_sha256": SHOWDOWN_SHA256,
            "saved_fraction": round(1 - len(new) / len(old), 6),
            "views": {},
            "new_triangles": eng.audit(g)["triangles"],
            "new_names": len(g.owners),
            "old_names": len(base.owners),
        }
        (folder / "guard.jolt").write_bytes(g.source)
        (folder / "guard.forge").write_bytes(eng.build(g, "forge"))
        for name in g.cameras:
            a, b = eng.render(base, name), eng.render(g, name)
            mask_a, mask_b = eng.mask(base, name, base.owners), eng.mask(g, name, g.owners)
            area = sum(x | y for x, y in zip(mask_a, mask_b))
            iou = sum(x & y for x, y in zip(mask_a, mask_b)) / area
            data, diff = delta(a, b, paint=True)
            data["silhouette_iou"] = round(iou, 6)
            report["views"][name] = data
            (folder / f"{name}.png").write_bytes(strip([a, b, diff]).png())
            if iou < 0.92 or data["mean_rgb"] > 12:
                raise SystemExit(f"Guard comparison regressed in {name}")
        with tempfile.TemporaryDirectory(prefix="Designflow benchmark ") as tmp:
            db = Path(tmp) / "Guard.db"
            start = initialize(db, parse(example("guard")), eng, {})
            sess = Session(db, eng)
            try:
                request = {
                    "op": "propose",
                    "rev": start["rev"],
                    "only": ["gem"],
                    "options": [
                        {
                            "name": "cut",
                            "changes": {"set": {"stone": "53mm"}},
                            "repairs": [{"set": {"stone": "39mm"}}],
                        },
                        {"name": "light", "changes": {"set": {"power": 4}}},
                    ],
                }
                proposal = sess.handle(request)
                accept = {"op": "accept", "rev": start["rev"], "token": proposal["token"]}
                accepted = sess.handle(accept)
                review = {"op": "preview", "view": "front", "compare": start["rev"]}
                reviewed = sess.handle(review)
                if not all(r.get("ok") for r in (proposal, accepted, reviewed)):
                    raise SystemExit("Accepted-loop benchmark failed")
                (folder / "accepted.png").write_bytes(sess.artifact[1])
                report["hot_session"] = sess.metrics()
                report["winner"] = proposal["winner"]
                samples["requests"] = b"".join(encoded(x) + b"\n" for x in (request, accept, review))
                samples["replies"] = b"".join(encoded(x) + b"\n" for x in (proposal, accepted, reviewed))
            finally:
                sess.close()
        report["bytes"] = {k: len(v) for k, v in samples.items()}
        if ranks:
            # Optional and strictly offline. Bind the installed tokenizer to the
            # reviewed local rank table, with no network fallback.
            from unittest.mock import patch
            import tiktoken
            from tiktoken_ext import openai_public
            from tiktoken.load import load_tiktoken_bpe

            expected = "446a9538cb6c348e3516120d7c08b09f57c36495e2acfffe59a5bf8b0cfb1a2d"
            if digest(ranks.read_bytes()) != expected:
                raise SystemExit("Expected an offline o200k_base rank table")
            table = load_tiktoken_bpe(str(ranks.absolute()), expected_hash=expected)
            with patch.object(openai_public, "load_tiktoken_bpe", return_value=table):
                codec = tiktoken.Encoding(**openai_public.o200k_base())
            report["local_o200k_base"] = {
                k: len(codec.encode_ordinary(v.decode())) for k, v in samples.items()
            }
        (folder / "report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        print(json.dumps(report, indent=2))
    finally:
        eng.close()


def blender_check(path):
    """Use Blender's actual importer in a disposable background process."""
    import bpy

    assert bpy.app.background and not bpy.data.filepath
    assert path.is_file() and path.suffix == ".glb"
    bpy.ops.wm.read_factory_settings(use_empty=True)
    assert bpy.ops.import_scene.gltf(filepath=str(path.resolve()), merge_vertices=False) == {"FINISHED"}
    scene = bpy.context.scene
    arm = scene.objects["rune"].find_armature()
    assert {b.name for b in arm.data.bones} == {"root", "pulse"}
    # Blender adds a display mesh shared by joint custom shapes.
    extra = {b.custom_shape for b in arm.pose.bones if b.custom_shape}
    meshes = [o for o in scene.objects if o.type == "MESH" and o not in extra]
    graph = compile_graph(parse(example("guard")))
    assert {o.name for o in meshes} == graph.owners.keys()
    assert len(meshes) == 605 and sum(len(o.data.polygons) for o in meshes) == 66000
    assert all(o.data.uv_layers.active and o.active_material for o in meshes)
    for name, axis, dimension in (("blade", 2, 0.913), ("hawk", 0, 0.268)):
        obj = scene.objects[name]
        coords = [(obj.matrix_world @ v.co)[axis] for v in obj.data.vertices]
        assert abs(max(coords) - min(coords) - dimension) < 0.00001
    anim = arm.animation_data
    anim.use_nla = False
    anim.action = next(a for a in bpy.data.actions if a.name.startswith("inscription"))
    if hasattr(anim, "action_slot"):
        anim.action_slot = anim.action.slots[0]
    samples = []
    for t in (0, 0.5, 1):
        frame = t * scene.render.fps / scene.render.fps_base
        scene.frame_set(int(frame), subframe=frame - int(frame))
        rune = scene.objects["rune"].evaluated_get(bpy.context.evaluated_depsgraph_get())
        samples.append(rune.matrix_world @ rune.data.vertices[0].co)
    assert (samples[0] - samples[2]).length < 1e-6
    assert abs(samples[1].y - samples[0].y + 0.001) < 1e-6
    print("Designflow Blender pass: 605 named meshes, 66000 triangles, UVs, materials, 2 bones, 1 mm pulse")


if __name__ == "__main__" and "--blender-check" in sys.argv:
    blender_check(Path(sys.argv[sys.argv.index("--blender-check") + 1]))
elif __name__ == "__main__":
    parser = argparse.ArgumentParser(add_help=False)
    parser.add_argument("--engine", type=Path)
    parser.add_argument("--compare", type=Path)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--ranks", type=Path)
    args, rest = parser.parse_known_args()
    ENGINE = (args.engine or default_engine()).absolute()
    if args.compare:
        if not args.out:
            parser.error("--compare requires --out NEW_DIRECTORY")
        benchmark(args.compare, args.out, args.ranks)
    else:
        unittest.main(argv=[sys.argv[0], *rest])
