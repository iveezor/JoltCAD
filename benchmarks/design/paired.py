"""Alternate two trusted local evaluation builds and retain every resident sample."""
import argparse
import json
import math
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import sys
from tempfile import TemporaryDirectory

from sessions import check_identity

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "comparison"))
from evaluation import select_fixtures  # noqa: E402
from fixtures import fixture  # noqa: E402


def summarize(rows):
    result = {}
    for field in ("reopen_ns", "commit_ns", "export_ns", "allocations", "allocated_bytes"):
        values = sorted(r[field] for r in rows)
        result[field] = {"median": statistics.median(values),
                         "p95": values[math.ceil(.95 * len(rows)) - 1]}
    return result


def measure(opts, case):
    env = dict(os.environ, JOLTCAD_GPU="off", JOLTCAD_TIMINGS="off", RAYON_NUM_THREADS="3",
               JOLTCAD_NO_DESKTOP="1", JOLTCAD_NO_UPDATE="1")
    jobs = {}
    for tag, path, exe in (("baseline", opts.before, opts.before_runner),
                           ("candidate", opts.after, opts.after_runner)):
        jobs[tag] = (exe.resolve(strict=True), path / "runs" / case / "model/001/joltcad",
                     path / "cases" / case / "edit.jolt")
    files = ("original.forge", "original.glb", "revised.glb")
    a, b = jobs.values()
    if a[2].read_bytes() != b[2].read_bytes() or (
            (a[1] / files[0]).read_bytes() != (b[1] / files[0]).read_bytes()):
        raise ValueError("mismatched source or edit")
    for name in files[1:]:
        check_identity(a[1] / name, b[1] / name)
    motion = ["beat"] if fixture(case, 400)["rig"] else []
    rows = {tag: [] for tag in jobs}
    for block in range(8):
        for tag in (reversed(jobs) if block % 2 else jobs):
            exe, sample, edit = jobs[tag]
            with TemporaryDirectory(dir=opts.output.parent) as tmp:
                for name in files:
                    shutil.copyfile(sample / name, Path(tmp) / name)
                subprocess.run([exe, tmp, edit.resolve(), "100", *motion], env=env, check=True)
                batch = json.loads((Path(tmp) / "resident.json").read_bytes())
                if len(batch) != 100:
                    raise ValueError("expected 100 resident samples after warm-up")
                rows[tag].extend(batch)
    result = {tag: summarize(samples) for tag, samples in rows.items()}
    print(case, result, flush=True)
    return {"fixture": case, "summary": result, "samples": rows}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("before", "after", "output"):
        parser.add_argument(arg, type=Path)
    for arg in ("--before-runner", "--after-runner"):
        parser.add_argument(arg, type=Path, required=True,
                            help="Trusted executable built by the corresponding local evaluation run")
    parser.add_argument("--fixtures", default="switch", help="one case, comma-separated set or all")
    opts = parser.parse_args()
    if opts.output.exists():
        raise FileExistsError(opts.output)
    cases = select_fixtures(opts.fixtures)
    data = {case: measure(opts, case) for case in cases}
    with opts.output.open("x", encoding="utf-8") as dest:
        json.dump(data[cases[0]] if len(cases) == 1 else data, dest, indent=2)
        dest.write("\n")
