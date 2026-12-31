"""Exercise the installed CLI outside its package, including recovery and memory limits."""
from __future__ import annotations

import json
import os
from pathlib import Path
import platform
import re
import struct
import subprocess
import sys
import tempfile

from PIL import Image, ImageStat


def main(binary, compact=False):
    binary = Path(binary).resolve(strict=True)
    if compact:
        # On every OS, the compact CLI launcher lives beside the API.
        api = (binary.parent / "API.md").read_text(encoding="utf-8")
        for link in re.findall(r"\]\(([^)]+)\)", api):
            local = link.split("#", 1)[0]
            if local and "://" not in local:
                assert (binary.parent / local).is_file(), f"missing compact link {local}"
    with tempfile.TemporaryDirectory(prefix="JoltCAD São Paulo ") as scratch:
        root = Path(scratch)
        project = root / "Vérification 山"
        project.mkdir()
        doc = project / "Polished surface.forge"
        env = {**os.environ, "HOME": str(root), "USERPROFILE": str(root),
               "LOCALAPPDATA": str(root / "local"), "XDG_CACHE_HOME": str(root / "cache"),
               "JOLTCAD_GPU": "off", "JOLTCAD_NO_UPDATE": "1", "JOLTCAD_NO_DESKTOP": "1",
               "JOLTCAD_TIMINGS": "off", "JOLTCAD_PYTHON": sys.executable,
               "RAYON_NUM_THREADS": "2", "PYTHONUTF8": "1"}
        for key in ("JOLTCAD_BIN", "JOLTCAD", "JOLTCAD_BOOTSTRAP", "JOLTCAD_TEXTURE_MIB",
                    "JOLTCAD_HISTORY_MIB"):
            env.pop(key, None)

        def call(*args, fail=False, settings=None):
            proc = subprocess.run([binary, *args], cwd=root, env={**env, **(settings or {})},
                                  text=True, encoding="utf-8", capture_output=True, timeout=180)
            if fail:
                assert proc.returncode > 0 and "panicked at" not in proc.stderr, (args, proc)
                return proc.stderr
            assert proc.returncode == 0, (args, proc.stdout[-300:], proc.stderr[-500:])
            return proc.stdout.strip()

        def run(*args, **kwargs):
            return call("run", doc, *args, **kwargs)

        def data(reply):
            rev, body = reply.split(" ", 1)
            assert rev.startswith("rev=")
            return json.loads(body)

        index = json.loads(call("capabilities"))
        assert call("--version") == "joltcad " + index["engine"]
        assert index["limits"]["texture_bytes"] == 256 << 20
        assert all(index["compiled"][k] for k in ("gpu", "reference", "sculpt"))
        # Workers must come from the trusted installation, even with a
        # conflicting Python package and a script under the caller's cwd.
        for worker in index["workers"]:
            name = worker["id"]
            assert worker["installed"], worker
            fake = root / "scripts" / (name + ".py")
            fake.parent.mkdir(exist_ok=True)
            fake.write_text("raise SystemExit('wrong worker')", encoding="utf-8")
            assert "usage:" in call(name, "--help").lower()
        if not compact:
            for name in ("evaluation", "interchange", "designflow"):
                assert json.loads(call(name, "selftest")), name

        initial = run("mat Plate 746657 .78 .29;mat Line 746657 .78 .29;"
                      "finish Plate coat=.7 anisotropy=.45;emission Line 2ABEFF 2;"
                      "box shell 1.2 .55 .25 :Plate;fillet shell .045 4 edges=z:max;"
                      "box line .58 .06 .02 @0,0,.137 :Line;"
                      "camera Front 1 -2 1.3 0 0 0 40 36 128 96;lighting studio 14;require")
        v0 = initial.split()[0][4:]
        assert v0 == "bd7561b206803261", v0
        original = doc.read_bytes()
        run("export Before.glb")
        raw = (project / "Before.glb").read_bytes()
        assert struct.unpack_from("<4sII", raw) == (b"glTF", 2, len(raw))
        glb = json.loads(raw[20:20 + struct.unpack_from("<I", raw, 12)[0]])
        assert {m["name"] for m in glb["materials"]} == {"Line", "Plate"}
        names = set(glb["extensionsUsed"])
        assert {"KHR_materials_emissive_strength", "KHR_materials_clearcoat",
                "KHR_materials_anisotropy"} <= names, names
        assert "flagged=0" in run("check")
        changed = run("--rev", v0, "move line 0 .1 0;require").split()[0][4:]
        assert changed != v0
        assert "rev=" in run("--rev", v0, "move line 0 .1 0", fail=True)
        assert run("--rev", changed, "undo", settings={"JOLTCAD_HISTORY_MIB": "0"}).startswith("rev=" + v0)
        assert doc.read_bytes() == original
        # Simulate a leftover temporary write after power loss. Only the
        # original journal is authoritative. Never adopt or delete the orphan.
        orphan = project / ".forge-crash.tmp"
        orphan.write_bytes(b"invalid incomplete batch")
        run("export After.glb")
        assert (project / "After.glb").read_bytes() == raw
        # Use separate processes so a warm cache cannot mask lost material IDs.
        plate = project / "Baked plate.forge"
        call("run", plate, "box plate 1 .5 .1;unwrap plate 64")
        bake = "cavity plate 64 50 ridge=.6"
        call("run", plate, bake)
        call("run", plate, "export Baked.glb")
        call("run", plate, "cavity plate off")
        call("run", plate, bake)
        call("run", plate, "export Rebaked.glb")
        assert (project / "Rebaked.glb").read_bytes() == (project / "Baked.glb").read_bytes()
        assert "exist" in run("export After.glb", fail=True).lower()
        assert (project / "After.glb").read_bytes() == raw and orphan.is_file()

        a, b = (root / s for s in ("CPU first.png", "CPU reopen.png"))
        call("render", doc, a, "Front")
        call("render", doc, b, "Front")
        with Image.open(a) as image, Image.open(b) as other:
            assert image.size == (128, 96) and image.tobytes() == other.tobytes()
            stats = ImageStat.Stat(image.convert("RGB"))
            assert min(stats.stddev) > 5
            means = [round(v, 2) for v in stats.mean]
            # Compare Linux's fixed camera fixture with a two-code-value
            # per-channel mean allowance for platform math and raster edges.
            assert all(abs(v - ref) <= 2 for v, ref in
                       zip(means, (106.73, 179.43, 200.77))), means
        fallback = data(run("gpucheck Front backend=auto runs=1"))
        assert fallback["backend"] == "cpu" and "disabled" in fallback["cpu_fallback"]
        assert "disabled" in run("gpucheck Front backend=gpu runs=1", fail=True)
        actual = data(run("gpucheck Front backend=auto runs=2", settings={"JOLTCAD_GPU": "auto"}))
        for name, row in actual["passes"].items():
            if "gpu_us" in row:
                assert row["within_tolerance"], (name, row)
        # Use the renderer's own CPU reference for this adapter. Shading is
        # linear, and individual pass tolerances are reported in gpucheck.
        assert doc.read_bytes() == original

        # Path traced pictures on this adapter, if any, and on the processor.
        shots = {}
        for name, device in (("Auto", "auto"), ("Processor", "cpu")):
            note = run(f"photo Front {name}.png quality=draft samples=16 device={device}",
                       settings={"JOLTCAD_GPU": "auto"})
            with Image.open(project / f"{name}.png") as image:
                assert image.size == (128, 96)
                shots[name] = (ImageStat.Stat(image.convert("RGB")).mean, note.split(" on ")[-1])
        assert all(abs(a - b) < 6 for a, b in zip(shots["Auto"][0], shots["Processor"][0])), shots
        for name, device in (("IconAuto", "auto"), ("IconProcessor", "cpu")):
            run(f"icon * {name}.png size=96 samples=16 device={device}", settings={"JOLTCAD_GPU": "auto"})
            with Image.open(project / f"{name}.png") as image:
                assert image.size == (96, 96) and image.mode == "RGBA"
                clear = image.getchannel("A")
                assert clear.getpixel((0, 0)) == 0 and clear.getextrema() == (0, 255)
                shots[name] = ImageStat.Stat(image.convert("RGB"), clear.point(lambda a: 255 * (a > 127))).mean
        assert all(abs(a - b) < 8 for a, b in zip(shots["IconAuto"], shots["IconProcessor"])), shots
        assert doc.read_bytes() == original

        # The host file system decides whether name case is significant.
        Image.new("RGB", (8, 8), (10, 30, 50)).save(project / "Finish.png")
        sensitive = not (project / "finish.png").exists()
        run("trial mat detail FFFFFF 0 .4 finish.png", fail=sensitive)
        run("trial mat detail FFFFFF 0 .4 Finish.png")
        run("trial mat demo FFFFFF 0 .4 mossTeal")
        if not compact:
            Image.new("L", (4096, 4096), 127).save(project / "Large.png")
            Image.new("L", (4097, 8), 127).save(project / "Over.png")
            assert "4096" in run("mat bad FFFFFF 0 .5 Over.png", fail=True)
            limited = {"JOLTCAD_TEXTURE_MIB": "4", "JOLTCAD_HISTORY_MIB": "0"}
            limits = json.loads(call("capabilities", settings=limited))["limits"]
            assert limits["texture_bytes"] == 4 << 20 and limits["history_cache_bytes"] == 0
            err = run("mat big FFFFFF 0 .5 Large.png", settings=limited, fail=True)
            assert "before PNG decode" in err, err
            run("trial mat big FFFFFF 0 .5 Large.png")
            assert doc.read_bytes() == original
        print(json.dumps({"os": platform.system(), "arch": platform.machine(), "compact": compact,
                          "case_sensitive": sensitive, "cpu_mean_rgb": means,
                          "adapter": actual["backend"], "fallback": actual.get("cpu_fallback"),
                          "photo": shots["Auto"][1], "glb_bytes": len(raw), "revision": v0}))


if __name__ == "__main__":
    main(sys.argv[1], "--compact" in sys.argv[2:])
