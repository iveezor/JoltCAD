"""Offline evaluation tests. Add --joltcad and optionally --blender for real engine checks."""
import argparse
import copy
import csv
import json
import re
import struct
import subprocess
import sys
import tempfile
import unittest
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
HERE = ROOT/"benchmarks"/"comparison"
sys.path.insert(0, str(HERE))

import blind
from common import PROTOCOL, canonical, load, save, sha
from fixtures import BUILDERS, fixture, jolt
from measure import CLOCKS, HELPERS, case_dir, picture_files
from statistics_report import clustered, distribution, gate, summarize, traces
from validate import GLB, audit, png, revision

JOLT = BLENDER = LIB = DEPS = None


def invoke(*args, status=0, cwd=None):
    cmd = [sys.executable, "-I", HERE/"evaluation.py", *map(str, args)]
    result = subprocess.run(cmd, capture_output=True, text=True, check=False, cwd=cwd, timeout=600)
    if result.returncode != status:
        raise AssertionError(f"{cmd} expected {status}, received {result.returncode}\n"
                             f"{result.stdout}\n{result.stderr}")
    return result


class Files(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(prefix="evaluation with spaces ")
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)


class Inputs(Files):
    def test_help_and_portable_plan(self):
        self.assertIn("offline", invoke("--help", cwd=self.root).stdout.lower())
        self.assertIn("self_test", invoke("self-test", cwd=self.root).stdout)
        self.assertEqual(json.loads(invoke("selftest", cwd=self.root).stdout)["self_test"], "passed")
        invoke("plan", "--out", self.root/"cases", cwd=self.root)
        spec = load(self.root/"cases/plan.json")
        self.assertEqual(set(spec["cases"]), set(BUILDERS))
        self.assertEqual({name for name, v in spec["cases"].items() if v["split"] == "development"},
                         {"sword", "car", "dragon"})
        heldout = {v["category"] for v in spec["cases"].values() if v["split"] == "heldout"}
        self.assertEqual(heldout, {"hand_tools", "vehicles", "rigged_characters", "commercial_props",
                                   "product_surfaces", "organics", "assemblies", "scenes", "small_edits"})
        for name in BUILDERS:
            folder = self.root/"cases"/"cases"/name
            sheet = fixture(name, 400)
            self.assertEqual(sha(canonical(sheet)), spec["cases"][name]["reference_sha256"])
            for filename, expected in zip(("design.jolt", "edit.jolt"), jolt(sheet)):
                self.assertEqual((folder/filename).read_text(encoding="utf-8"), expected)
                self.assertTrue(expected.endswith("require 100000\n"))
            self.assertTrue(set(sheet["edit"]) < set(sheet["parts"]))
            self.assertTrue(set(sheet["swatches"]) >= {"signal"})
        self.assertIn("scale guard 1.25 1 1", jolt(fixture("sword"))[1])
        self.assertIn("scale trimL 1 1 2", jolt(fixture("car"))[1])
        self.assertIn("scale portWing 1.2 1 1", jolt(fixture("dragon"))[1])

    def test_refuse_overwrite_untrusted_scripts_and_unbounded_work(self):
        sentinel = self.root/"source"
        save(sentinel, "keep me")
        invoke("plan", "--out", sentinel, status=2)
        self.assertEqual(sentinel.read_text(encoding="utf-8"), "keep me")
        for flags in (("--fixtures", "../switch"), ("--fixtures", "switch,switch"), ("--width", "30000")):
            invoke("plan", "--out", self.root/"invalid", *flags, status=2)
        self.assertFalse((self.root/"invalid").exists())
        bad = self.root/"fake"
        save(bad, "#!/bin/sh\ntouch unexpected\n")
        bad.chmod(0o700)
        invoke("run", "--joltcad", bad, "--out", self.root/"run", status=2, cwd=self.root)
        self.assertFalse((self.root/"unexpected").exists())
        invoke("run", "--joltcad", bad, "--out", self.root/"unused", "--trials", "51", status=2)
        invoke("run", "--joltcad", bad, "--out", self.root/"unused", "--review", status=2)
        self.assertFalse((self.root/"unused").exists())
        save(self.root/"duplicate.json", '{"x":1,"x":2}')
        with self.assertRaisesRegex(ValueError, "duplicate"):
            load(self.root/"duplicate.json")


def trace(i):
    # Deliberately artificial unit-scale counters, never written as a pilot result.
    return dict(id=f"attempt{i}", brief="dial", category="edits", tool="joltcad", route="native",
                status="ok", helpers=[], timestamps_ns=dict(prompt=0, first_useful_preview=91_000_000,
                edit_requested=102_000_000, accepted_revision=109_000_000, generator=30_000_000,
                portable_model=35_000_000, finished_image=70_000_000),
                queue_ns=2_000_000, remote_ns=[8_000_000, 13_000_000], cache_hits=1, tokens=10)


class ClockTests(Files):
    def test_clocks_and_failed_attempt_cost(self):
        rows = [trace(i) for i in range(20)]
        rows.append(dict(trace(21), status="abandoned", failure_code="rejected", tokens=40))
        rows.append(dict(trace(22), status="timeout", failure_code="deadline", tokens=20))
        rows.append(dict(trace(23), helpers=["external emission fix"], tokens=0))
        source = self.root/"clocks.json"
        save(source, dict(schema="joltcad.clocks.v1", observations=rows))
        invoke("clocks", "--input", source, "--out", self.root/"summary.json")
        group, = load(self.root/"summary.json")["tasks"]
        self.assertEqual((group["successes"], group["failed"], group["timeouts"]), (20, 3, 1))
        self.assertEqual([group["clocks_ms"][k]["median"] for k in CLOCKS], [91, 7, 5, 40])
        self.assertEqual(group["clocks_ms"]["prompt_to_preview"]["p95"], 91)
        self.assertEqual(group["activity"]["remote_calls"]["median"], 2)
        self.assertEqual(group["activity"]["remote_ms"]["median"], 21)
        self.assertEqual(group["activity"]["cache_hits"]["median"], 1)
        self.assertEqual(group["tokens_per_accepted_asset"], 13)
        self.assertIn("native claim", group["failures"][-1]["reason"])
        strict = invoke("clocks", "--input", source, "--out", self.root/"strict.json",
                        "--fail-on-error", status=1)
        self.assertEqual(json.loads(strict.stdout)["failed"], 3)
        self.assertEqual(load(self.root/"strict.json"), load(self.root/"summary.json"))
        original = source.read_bytes()
        invoke("clocks", "--input", source, "--out", source, status=2)
        self.assertEqual(source.read_bytes(), original)

    def test_engine_phases_keep_failed_viewer_and_cold_events_separate(self):
        event = dict(v=1, event="request", outcome="committed", elapsed_us=512, cache="warm",
                     preview_hit=False, phases_us=dict(receive=10, commit=501),
                     client_ms=dict(generation=8.5, queue=.5), unix_ms=1234)
        rows = [event, dict(event, cache="cold", client_ms=None, outcome="deadline"),
                dict(event, preview_hit=True, outcome="ok"), dict(event, outcome="replayed"),
                dict(v=1, event="viewer", unix_ms=1250, reload_to_frame_us=42, write_to_frame_us=None)]
        save(self.root/"timings.jsonl", "\n".join(map(json.dumps, rows))+"\n")
        invoke("phases", "--input", self.root/"timings.jsonl", "--out", self.root/"phases.json")
        report = load(self.root/"phases.json")
        self.assertEqual(len(report["requests"]), 4)
        self.assertEqual(report["requests"][3]["outcome"], "replayed")
        self.assertEqual(report["requests"][1]["outcome"], "deadline")
        self.assertEqual(report["requests"][0]["client_ms"]["generation"]["median"], 8.5)
        self.assertEqual(report["viewer"]["reload_to_frame_us"]["median"], 42)
        self.assertIsNone(report["viewer"]["write_to_frame_us"]["median"])
        self.assertNotIn("prompt_to_preview", json.dumps(report))

    def test_controlled_external_footprint_gate(self):
        rows = [dict(trace(i), retries=0, manual_fixes=0, peak_ram_bytes=1000, peak_vram_bytes=200,
                     binary_bytes=400, download_bytes=180, disk_write_bytes=4096, allocations=20,
                     allocated_bytes=300) for i in range(20)]
        controls = dict(host="test-host", model="test-model", phase="warm", workload="test-set",
                        size=[320, 256], time_limit_ms=110, peak_ram_limit_bytes=1400, retry_limit=0)
        base = dict(schema="joltcad.clocks.v1", controls=controls, observations=rows)
        self.assertTrue(gate(base, base, require_all=True)["passed"])
        new = copy.deepcopy(base)
        for row in new["observations"]:
            row["tokens"] = 12
        new["observations"][0].update(peak_vram_bytes=300, retries=1)
        new["observations"][0]["timestamps_ns"]["first_useful_preview"] = 111_000_000
        save(self.root/"baseline.json", base)
        save(self.root/"candidate.json", new)
        invoke("gate", "--input", self.root/"candidate.json", "--baseline", self.root/"baseline.json",
               "--out", self.root/"gate.json", "--require-all", status=1)
        result = load(self.root/"gate.json")
        for reason in ("peak_vram_bytes.max", "tokens_per_accepted_asset", "absolute budget", "retry budget"):
            self.assertTrue(any(reason in f for f in result["failures"]))
        self.assertIsNone(result["lead"])
        for field, value in (("manual_fixes", 1), ("peak_ram_bytes", 1600), ("allocations", None),
                             ("tokens", None)):
            candidate = copy.deepcopy(base)
            candidate["observations"][0][field] = value
            self.assertFalse(gate(candidate, base)["passed"])
        short = dict(base, observations=rows[:19])
        self.assertFalse(gate(short, short)["passed"])
        new["controls"]["model"] = "different-model"
        with self.assertRaisesRegex(ValueError, "matched host"):
            gate(new, base)
        new["controls"] = controls
        new["observations"][0]["id"] = "unpaired"
        with self.assertRaisesRegex(ValueError, "unmatched"):
            gate(new, base)

    def test_no_prompt_substitution_or_short_tail(self):
        item = trace(1)
        item["timestamps_ns"] = dict(generator=6, portable_model=9)
        result = traces(dict(schema="joltcad.clocks.v1", observations=[item]))
        self.assertIsNone(result["tasks"][0]["clocks_ms"]["prompt_to_preview"]["median"])
        self.assertIsNone(distribution(range(19))["p95"])
        self.assertEqual(distribution(range(1, 21))["p95"], 19)
        for bad in (dict(prompt=15, first_useful_preview=13), dict(portable_model=3), dict(start=3),
                    dict(generator=0, portable_model=True)):
            with self.assertRaises(ValueError):
                traces(dict(schema="joltcad.clocks.v1", observations=[dict(item, timestamps_ns=bad)]))
        with self.assertRaisesRegex(ValueError, "duplicate"):
            traces(dict(schema="joltcad.clocks.v1", observations=[item, item]))
        with self.assertRaisesRegex(ValueError, "disclosure"):
            traces(dict(schema="joltcad.clocks.v1", observations=[dict(item, route="helper")]))
        for field in ("queue_ns", "cache_hits", "tokens"):
            with self.assertRaisesRegex(ValueError, "integer"):
                traces(dict(schema="joltcad.clocks.v1", observations=[dict(item, **{field: .5})]))


def unit_run():
    """Small in-memory observations to test rejection paths, unrelated to published measurements."""
    sheet = fixture("moth", 320)
    source, edit = jolt(sheet)
    meta = dict(reference_sha256=sha(canonical(sheet)), split=sheet["split"],
                jolt_sha256=sha(source.encode()), edit_sha256=sha(edit.encode()),
                category=sheet["category"], motion=True)
    engines = {name: dict(binary_bytes=1000, download_bytes=None) for name in ("joltcad", "blender")}
    plan = dict(schema=PROTOCOL["schema"], protocol_sha256=sha(canonical(PROTOCOL)), size=[320,256],
                cases={"moth": meta}, host="test", model="none (scripted replay)", engines=engines, trials=5, warm=20,
                require_labels=True, review=False, timeout_seconds=60, routes=["native"],
                retries=0, helpers=HELPERS, harness={})
    rows = []
    for i in range(1, 6):
        for n, tool in enumerate(engines):
            asset = dict(sha256="test", rig="verified", triangles=300, meshes=len(sheet["parts"]), bytes=3000, material_labels=True)
            imported = dict(poses=5, excursion_m=.8, loop_seam_m=0, max_pose_error_m=0, triangles=300, meshes=len(sheet["parts"]))
            protected = dict(passed=True, changed=sorted(sheet["edit"]),
                             protected=len(sheet["parts"])-len(sheet["edit"]), lost_references=[], unintended_changes=[], missing_edits=[],
                             topology=[], uv=[], material=[], weights=[], changed_rig=False)
            q = dict(original=asset, revised=dict(asset, sha256="edited"), revision=protected)
            q["import"] = dict(original=imported, revised=imported)
            sample = dict(reopen_ns=1000, commit_ns=1000, export_ns=1000, allocations=100, allocated_bytes=400)
            stages = ["create", "edit", "reopen", "finish", "verify"]
            if tool == "joltcad":
                stages.extend(("export", "reexport"))
            if i == 1:
                stages.append("resident")
            rows.append(dict(brief="moth", tool=tool, route="native", trial=i, order=(n+i-1)%2+1,
                             helpers=[], edits=sum(map(len, sheet["edit"].values())), status="ok", retries=0, manual_fixes=0, remote_calls=0, quality=q,
                             clocks_ms=dict(zip(CLOCKS, (None, 4, 10+n, 20+n))),
                             resources=dict(peak_ram_bytes=8000, reopen_ram_bytes=8000, output_bytes=8000,
                                            disk_write_bytes=60 if tool == "joltcad" else 40),
                             processes={stage: dict(milliseconds=1., peak_ram_bytes=8000, disk_write_bytes=10,
                                                       exit_code=0, timeout=False) for stage in stages},
                             resident=[sample.copy() for _ in range(20)] if i == 1 else []))
    return dict(plan=plan, observations=rows)


class GateTests(unittest.TestCase):
    def test_saved_pilot_replays_without_human_or_prompt_claims(self):
        data = load(HERE/"pilot.json")
        report = summarize(data)
        self.assertEqual(report["paired"][0]["complete_pairs"], 20)
        for task in report["tasks"]:
            self.assertEqual(task["resident"]["commit_ns"]["n"], 20)
            self.assertIsNotNone(task["resident"]["commit_ns"]["p95"])
            self.assertIsNone(task["clocks_ms"]["prompt_to_preview"]["median"])
        self.assertEqual(report["visual_quality"], "unrated")
        self.assertIsNone(report["lead"])

    def test_cli_gate_status_evidence_and_missing_coverage(self):
        pilot = HERE/"pilot.json"
        with tempfile.TemporaryDirectory() as temp:
            folder = Path(temp)
            args = ["gate", "--input", pilot, "--baseline", pilot]
            invoke(*args, "--out", folder/"identity.json")
            result = load(folder/"identity.json")
            self.assertTrue(result["passed"])
            self.assertTrue(any("peak_vram" in m for m in result["missing"]))
            self.assertTrue(any(x["metric"].endswith("cold_reopen_ms.p95") for x in result["comparisons"]))
            invoke(*args, "--require-all", "--out", folder/"strict.json", status=1)
            self.assertFalse(load(folder/"strict.json")["passed"])
            data = load(pilot)
            data["observations"][0]["status"] = "failed"
            data["observations"][0]["error"] = "deliberate integration fixture rejection"
            save(folder/"failed.json", data)
            invoke("gate", "--input", folder/"failed.json", "--baseline", pilot, "--out",
                   folder/"rejected.json", status=1)
            self.assertIn("at least one failed task or incomplete pair", load(folder/"rejected.json")["failures"])

    def test_baseline_and_predeclared_margins(self):
        base = unit_run()
        same = copy.deepcopy(base)
        self.assertTrue(gate(base, same)["passed"])
        self.assertFalse(gate(base, same, require_all=True)["passed"])
        same["plan"]["engines"]["joltcad"]["binary_bytes"] = 1050
        self.assertTrue(gate(same, base)["passed"])
        same["plan"]["engines"]["joltcad"]["binary_bytes"] = 1051
        self.assertFalse(gate(same, base)["passed"])
        same = copy.deepcopy(base)
        for s in same["observations"][0]["resident"][-2:]:
            s["commit_ns"] = 1101
        regression = gate(same, base)
        self.assertFalse(regression["passed"])
        self.assertTrue(any("commit_ns.p95" in reason for reason in regression["failures"]))
        same["plan"]["host"] = "another"
        with self.assertRaisesRegex(ValueError, "host"):
            gate(same, base)

    def test_fail_closed_including_failed_rigs_and_incomplete_pairs(self):
        data = unit_run()
        for mutate in (lambda row: row["quality"]["import"]["original"].update(loop_seam_m=.02),
                       lambda row: row["quality"].update({"import": None}),
                       lambda row: row.update(helpers=["light repair"]),
                       lambda row: row["quality"]["revision"].update(uv=["wing"]),
                       lambda row: row["clocks_ms"].update(prompt_to_preview=.7),
                       lambda row: row["clocks_ms"].update(generator_to_model=.1),
                       lambda row: row["resources"].update(disk_write_bytes=1),
                       lambda row: row["resources"].update(peak_ram_bytes=1),
                       lambda row: row["quality"]["revised"].update(sha256="test"),
                       lambda row: row["quality"]["revision"].update(changed=[]),
                       lambda row: row["quality"]["original"].update(sha256="drift"),
                       lambda row: row["processes"].pop("verify"),
                       lambda row: row.update(order=2)):
            copy_data = copy.deepcopy(data)
            mutate(copy_data["observations"][0])
            with self.assertRaises(ValueError):
                summarize(copy_data)
        partial = copy.deepcopy(data)
        partial["observations"].pop()
        with self.assertRaisesRegex(ValueError, "missing"):
            summarize(partial)
        partial = copy.deepcopy(data)
        partial["observations"][0].update(status="failed", error="import failed")
        summary = summarize(partial)
        self.assertFalse(summary["engineering_pass"])
        self.assertEqual(summary["paired"][0]["incomplete_pairs"], 1)
        self.assertFalse(summary["tasks"][0]["import_verified"])
        self.assertEqual(summary["paired"][0]["joltcad_minus_blender_ms"]["generator_to_model"]["median"], -1)
        self.assertIsNone(summary["lead"])
        self.assertFalse(gate(partial, data)["passed"])
        partial["observations"][0]["quality"]["revision"].update(passed=False, lost_references=["wing"])
        detail = summarize(partial)["tasks"][0]["revision"]
        self.assertEqual(detail["passed"], 4)
        self.assertEqual(detail["violations"][0]["lost_references"], ["wing"])
        del partial["observations"][0]["quality"]["revision"]
        self.assertEqual(summarize(partial)["tasks"][0]["revision"]["unchecked"], 1)

    def test_protected_area_comparison(self):
        part = dict(geometry="a", uv="x", weights="w", material="m", topology="t")
        before = dict(parts={"target": part, "protected": part.copy()}, rig="loop")
        after = copy.deepcopy(before)
        after["parts"]["target"]["geometry"] = "b"
        sheet = {"edit": {"target": {}}}
        self.assertTrue(revision(before, after, sheet)["passed"])
        after["parts"]["protected"]["geometry"] = "drift"
        after["parts"]["target"]["weights"] = "lost"
        after["rig"] = "broken"
        r = revision(before, after, sheet)
        self.assertFalse(r["passed"])
        self.assertEqual(r["unintended_changes"], ["protected"])
        self.assertEqual(r["weights"], ["target"])
        del after["parts"]["protected"]
        self.assertEqual(revision(before, after, sheet)["lost_references"], ["protected"])


def tiny_png(red):
    """A two-pixel codec fixture with deliberately identifying ancillary metadata."""
    def chunk(tag, payload):
        return struct.pack(">I", len(payload))+tag+payload+struct.pack(">I", zlib.crc32(tag+payload))
    return (b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR", struct.pack(">IIBBBBB", 2, 1, 8, 2, 0, 0, 0))
            +chunk(b"tEXt", b"Software\x00Identifying engine")
            +chunk(b"IDAT", zlib.compress(bytes([0, red, 4, 5, 6, 7, 8])))+chunk(b"IEND", b""))


class BlindTests(Files):
    def make_study(self, n=2):
        cases = []
        for i in range(n):
            name = f"case{i}"
            cases.append(dict(id=name, category="characters", split="heldout", motion=i%2 == 0,
                              reference="A red wingtip. </script><div> must remain text."))
            for j, tool in enumerate(("joltcad", "blender")):
                directory = self.root/"art"/name/tool
                directory.mkdir(parents=True)
                for file in picture_files({"rig": i%2 == 0}):
                    (directory/file).write_bytes(tiny_png(2*i+j))
        cases[0]["reference_png"] = True
        (self.root/"art/case0/reference.png").write_bytes(tiny_png(123))
        path = self.root/"study.json"
        save(path, dict(schema="joltcad.visual.v1", route="shared", size=[2, 1], briefs=cases))
        return path

    def votes(self, key, choices):
        # Known answers for a scoring unit test, discarded with this test's temporary directory.
        files = []
        for reviewer, winner in zip(sorted({a["reviewer"] for a in key["assignments"].values()}), choices):
            file = self.root/(reviewer+".csv")
            with file.open("x", newline="", encoding="utf-8") as stream:
                writer = csv.writer(stream)
                writer.writerow(blind.HEADER)
                for pair, a in key["assignments"].items():
                    if a["reviewer"] != reviewer:
                        continue
                    vote = ("tie" if winner == "tie" else
                            next(k for k, value in a["identity"].items() if value == winner))
                    for field in blind.criteria(key["briefs"][a["brief"]]["motion"]):
                        writer.writerow([pair, field, vote, 'comma, quote " and unicode — test'])
            files.append(file)
        return files

    def test_png_ancillary_stripping_and_bounds(self):
        path = self.root/"img.png"
        path.write_bytes(tiny_png(81))
        self.assertNotIn(b"Identifying", png(path, [2,1]))
        with self.assertRaises(ValueError):
            png(path, [1,2])
        path.write_bytes(tiny_png(81)[:-3])
        with self.assertRaises(ValueError):
            png(path, [2,1])

    def test_anonymous_synchronized_packets_and_no_invented_results(self):
        study = self.make_study()
        out = self.root/"review"
        invoke("blind", "--study", study, "--out", out, "--seed", 39)
        key = load(out/"private/key.json")
        self.assertEqual(len(key["assignments"]), 6)
        invoke("score", "--key", out/"private/key.json", "--out", self.root/"pending.json")
        status = load(self.root/"pending.json")
        self.assertEqual(status["received"], 0)
        self.assertTrue(all(row["joltcad_score"] is None for row in status["criteria"]))
        for packet in (out/"packets").iterdir():
            source = (packet/"review.html").read_text(encoding="utf-8")
            self.assertNotRegex(source.lower(), "blender|joltcad|private/key|identifying engine|https?://")
            raw = re.search(r'id="packet">(.*?)</script>', source).group(1)
            pages = json.loads(raw)
            self.assertTrue(all("</script>" in page["reference"] for page in pages))
            self.assertEqual(sum("referenceImage" in p for p in pages), 1)
            for page in pages:
                self.assertIn(page["id"], key["assignments"])
                self.assertEqual({page["left"]["alias"], page["right"]["alias"]}, {"A", "B"})
                if "motion" in page["criteria"]:
                    self.assertEqual(len(page["left"]["art"]["motion"]), 12)
                    self.assertEqual(len(page["right"]["art"]["motion"]), 12)
            with self.assertRaises(ValueError):
                blind.score(key, [packet/"blank.csv"])
        for name in key["briefs"]:
            labels = [a["identity"]["A"] for a in key["assignments"].values() if a["brief"] == name]
            self.assertEqual(set(labels[:2]), {"blender", "joltcad"})
        votes = self.votes(key, ["tie", "joltcad", "blender"])
        report = blind.score(key, votes, independent=True)
        self.assertTrue(all(row["joltcad_score"] == .5 for row in report["criteria"]))
        self.assertTrue(all(row["visual_preference"] is None for row in report["criteria"]))
        self.assertEqual(report["received"], 3)
        self.assertIn('quote "', report["comments"][0]["comment"])
        with self.assertRaisesRegex(ValueError, "replayed"):
            blind.score(key, [votes[0], votes[0]])
        lines = votes[0].read_text(encoding="utf-8").splitlines()
        votes[0].write_text("\n".join(lines[:-1]), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "incomplete"):
            blind.score(key, [votes[0]])

    def test_detail_packets_never_claim_a_tool_preference(self):
        study = load(self.make_study())
        study["schema"] = "joltcad.detail.v1"
        for case in study["briefs"]:
            folder = self.root/"art"/case["id"]
            (folder/"joltcad").rename(folder/"reduced")
            (folder/"blender").rename(folder/"master")
        manifest = self.root/"detail.json"
        save(manifest, study)
        out = self.root/"review"
        invoke("blind", "--study", manifest, "--out", out, "--seed", 57)
        key = load(out/"private/key.json")
        self.assertEqual(key["source"], "detail")
        self.assertTrue(all(set(a["identity"].values()) == {"reduced", "master"}
                            for a in key["assignments"].values()))
        for file in (out/"packets").glob("*/review.html"):
            html = file.read_text(encoding="utf-8").lower()
            self.assertIn("prefers-reduced-motion", html)
            self.assertNotRegex(html.replace("prefers-reduced-motion", ""), r"\b(?:master|reduced)\b")
        pending = blind.score(key, [])
        self.assertTrue(all(row["reduced_score"] is None for row in pending["criteria"]))
        files = self.votes(key, ["reduced", "reduced", "tie"])
        result = blind.score(key, files, independent=True)
        for row in result["criteria"]:
            self.assertAlmostEqual(row["reduced_score"], 2.5/3)
            self.assertNotIn("joltcad_score", row)
            self.assertFalse(row["primary_eligible"])
        for row in result["by_brief"]:
            self.assertEqual((row["reduced"], row["master"], row["ties"]), (2, 0, 1))
        key["source"] = "external"
        with self.assertRaisesRegex(ValueError, "invalid side"):
            blind.score(key, files)
        study["briefs"][0]["reference"] = "Prefer the reduced mesh."
        with self.assertRaisesRegex(ValueError, "variant names"):
            list(blind.external(manifest, "shared", study))

    def test_cluster_by_brief_and_predeclared_primary(self):
        study = self.make_study(30)
        out = self.root/"review"
        blind.prepare(study, out, "shared", 3, 11, imported=True)
        key = load(out/"private/key.json")
        votes = self.votes(key, ["joltcad"]*3)
        self.assertTrue(all(not x["primary_eligible"] for x in blind.score(key, votes)["criteria"]))
        report = blind.score(key, votes, independent=True)
        approved, = [x for x in report["criteria"] if x["primary_eligible"]]
        self.assertEqual((approved["criterion"], approved["visual_preference"]),
                         ("reference_likeness", "joltcad"))
        self.assertEqual(next(x for x in report["criteria"] if x["criterion"] == "motion")["briefs"], 15)
        self.assertIsNone(report["lead"])
        self.assertIsNone(clustered([1]))
        self.assertEqual(clustered([0, 1]), [0, 1])

    def test_multiple_categories_require_a_registered_primary(self):
        study = self.make_study()
        data = load(study)
        data["briefs"][1]["category"] = "props"
        for label, primary in (("exploratory", None), ("registered", "props")):
            source, output = self.root/(label+".json"), self.root/label
            save(source, dict(data, primary_category=primary))
            blind.prepare(source, output, "shared", 3, 11, imported=True)
            key = load(output/"private/key.json")
            self.assertEqual(blind.score(key, [])["primary_category"], primary)
            key["protocol_sha256"] = "other"
            with self.assertRaisesRegex(ValueError, "protocol"):
                blind.score(key, [])
        source = self.root/"absent.json"
        save(source, dict(data, primary_category="absent"))
        with self.assertRaisesRegex(ValueError, "absent"):
            blind.prepare(source, self.root/"absent", "shared", 3, 11, imported=True)

    def test_external_guardrails(self):
        path = self.make_study()
        doc = load(path)
        for invalid in (dict(id="../escape"), dict(reference="Blender on the left")):
            bad = copy.deepcopy(doc)
            bad["briefs"][0].update(invalid)
            p = self.root/("bad"+str(len(invalid.keys()))+next(iter(invalid))+".json")
            save(p, bad)
            with self.assertRaises(ValueError):
                list(blind.external(p, "shared"))
        (self.root/"art/case0/blender/motion-04.png").unlink()
        with self.assertRaises(ValueError):
            list(blind.external(path, "shared"))


class Integration(Files):
    def test_real_generation_edit_and_rig_corruption(self):
        if not JOLT:
            self.skipTest("supply --joltcad to run the native fixtures")
        folder = self.root/"native sweep"
        invoke("run", "--joltcad", JOLT, "--fixtures", "all", "--out", folder)
        data = load(folder/"results.json")
        summary = summarize(data)
        self.assertEqual(len(summary["tasks"]), len(BUILDERS))
        self.assertTrue(summary["engineering_pass"])
        self.assertTrue(all(not x["import_verified"] for x in summary["tasks"]))
        for row in data["observations"]:
            self.assertIsNone(row["clocks_ms"]["prompt_to_preview"])
            self.assertEqual(row["quality"]["revision"]["changed"],
                             sorted(fixture(row["brief"])["edit"].keys()))
        case = case_dir(folder, "moth", "model", 1, "joltcad")
        source = case/"original.glb"
        original = source.read_bytes()
        parsed = GLB(source)
        mesh = parsed.doc["meshes"][0]["primitives"][0]
        for attribute, error in (("WEIGHTS_0", "weights"), ("NORMAL", "normals")):
            accessor = parsed.doc["accessors"][mesh["attributes"][attribute]]
            view = parsed.doc["bufferViews"][accessor["bufferView"]]
            offset = len(original)-len(parsed.data)+view.get("byteOffset", 0)+accessor.get("byteOffset", 0)
            broken = bytearray(original)
            struct.pack_into("<fff", broken, offset, 9., 9., 9.)
            target = self.root/(attribute+".glb")
            target.write_bytes(broken)
            with self.assertRaisesRegex(ValueError, error):
                audit(target, fixture("moth"))
        self.assertEqual(source.read_bytes(), original)
        self.assertTrue((case/"uv.svg").is_file())
        invoke("summarize", "--input", folder/"results.json", "--out", self.root/"repeat.json")
        self.assertEqual(load(self.root/"repeat.json"), summary)

    def test_real_pair_and_blind_packet(self):
        if not (JOLT and BLENDER):
            self.skipTest("supply --joltcad and --blender for the paired test")
        folder = self.root/"pair"
        warm = ["--joltcad-lib", LIB, "--warm", "2"] if LIB else []
        if DEPS:
            warm.extend(("--rust-deps", DEPS))
        invoke("run", "--joltcad", JOLT, "--blender", BLENDER, "--fixtures", "moth",
               "--routes", "shared", "--review", "--width", "160", "--out", folder, *warm)
        data = load(folder/"results.json")
        self.assertEqual(len(data["observations"]), 2)
        for row in data["observations"]:
            self.assertEqual(len(row["pictures"]), 16)
            self.assertEqual(row["quality"]["import"]["revised"]["poses"], 5)
            if LIB:
                self.assertEqual(len(row["resident"]), 2)
        invoke("blind", "--run", folder, "--out", self.root/"review")
        picture = case_dir(folder, "moth", "shared", 1, "joltcad")/"clay.png"
        picture.write_bytes((picture.parent/"profile.png").read_bytes())
        invoke("blind", "--run", folder, "--out", self.root/"altered", status=2)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--joltcad", type=Path)
    parser.add_argument("--blender", type=Path)
    parser.add_argument("--joltcad-lib", type=Path)
    parser.add_argument("--rust-deps", type=Path)
    options = parser.parse_args()
    JOLT, BLENDER, LIB, DEPS = options.joltcad, options.blender, options.joltcad_lib, options.rust_deps
    if (BLENDER and not JOLT) or (LIB and not BLENDER) or (DEPS and not LIB):
        parser.error("use --joltcad, then optionally --blender, --joltcad-lib and --rust-deps")
    unittest.main(argv=[sys.argv[0]], verbosity=2)
