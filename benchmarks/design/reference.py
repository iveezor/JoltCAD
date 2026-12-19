"""Seed-separated linear reference convergence checks. Standard library only."""
import argparse
import array
import json
import math
import os
from pathlib import Path
import statistics
import subprocess
import sys
import time

CASES = {
    "metal": "mat Surface B4BBC3 .96 .32;finish Surface anisotropy=.62 angle=47 coat=.45 coat_rough=.24",
    "glass": "mat Surface FFFFFF 0 .06;finish Surface transmission=.98 ior=1.52 thickness=.09 attenuation=5BAFC0 distance=.44",
    "skin": "mat Surface EAB994 0 .78;subsurface Surface .58 .085 FFDBC1;finish Surface scatter=.13,.061,.039",
    "emission": "mat Surface 5B6673 .73 .4;mat Bright 0F9AC9;emission Bright 22CAFF 7;box line .078 .08 .56 @0,-.565,0 :Bright",
}
STAGE = (
    ";mat Dark 222D34 .1 .65;mat White E0DFD7 0 .76;"
    "box ground 5 4 .1 @0,0,-.65 :Dark;box wall 3 .08 2 @0,1,.2 :White;"
    "box inset .32 .08 .85 @.07,.79,0 :Dark;sphere test .6 32 :Surface;"
    "light fill -.8 -.85 1.3 FFF5E8 3 3;lighting studio 14;"
    "camera c 0 -2.3 .13 0 0 0 48 36 64 64;lockview detail c detail crop=12,12,40,40"
)


def load_pfm(path):
    with path.open("rb") as h:
        if [h.readline().strip() for _ in range(3)] != [b"PF", b"40 40", b"-1.0"]:
            raise ValueError(f"unexpected film {path}")
        v = array.array("f", h.read())
        if sys.byteorder != "little":
            v.byteswap()
        if len(v) != 4800 or any(not math.isfinite(x) or x < 0 for x in v):
            raise ValueError(f"invalid linear radiance in {path}")
        return v


def rmse(a, b):
    return math.sqrt(statistics.mean((x - y) ** 2 for x, y in zip(a, b, strict=True)))


def benchmark(binary, out, spp):
    out.mkdir(parents=True, exist_ok=False)
    summary = {}
    for key, fixture in CASES.items():
        doc = out / f"{key}.forge"
        doc.write_text(fixture + STAGE, encoding="utf-8")

        def run(samples, seed):
            folder = f"{key}-{samples}-{seed}"
            cmd = f"reference @detail {folder} {samples} {seed} bounces=8 radius=.18"
            if key == "skin":
                cmd += " scatter=walk"
            start = time.perf_counter()
            proc = subprocess.run([binary, "run", doc, cmd], capture_output=True, text=True)
            elapsed = time.perf_counter() - start
            if proc.returncode:
                raise RuntimeError(f"{proc.stderr} {proc.stdout}")
            base = out / folder
            meta = json.loads((base / "manifest.json").read_text())
            return load_pfm(base / "linear.pfm"), elapsed * 1000, meta["elapsed_ms"]

        refs = [run(spp, seed) for seed in (5741, 9423)]
        left, right = (r[0] for r in refs)
        reference = [(a + b) / 2 for a, b in zip(left, right, strict=True)]
        scale = math.sqrt(statistics.mean(x * x for x in reference))
        rows = []
        for n in (2, 16, 128):
            pixels, end_to_end, render = run(n, 271)
            err = rmse(pixels, reference)
            rows.append({"samples": n, "rmse": err, "relative_rmse": err / scale,
                         "render_ms": render, "wall_ms": end_to_end})
        summary[key] = {"reference_spp": 2 * spp, "half_difference_rmse": rmse(left, right) / 2,
                        "reference_wall_ms": sum(r[1] for r in refs), "measures": rows}
        print(key, json.dumps(summary[key]), flush=True)
        (out / "report.json").write_text(json.dumps(summary, indent=2) + "\n")
    for key, entry in summary.items():
        trials = entry["measures"]
        if trials[-1]["rmse"] >= trials[0]["rmse"] or entry["half_difference_rmse"] > trials[-1]["rmse"]:
            raise AssertionError(f"{key} did not converge. Check reference sample size.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("new_folder", type=Path)
    parser.add_argument("--samples", type=int, default=2048, help="samples per independent reference")
    args = parser.parse_args()
    os.environ.update(JOLTCAD_GPU="off", JOLTCAD_NO_UPDATE="1", JOLTCAD_NO_DESKTOP="1")
    benchmark(args.binary.resolve(), args.new_folder.resolve(), args.samples)
