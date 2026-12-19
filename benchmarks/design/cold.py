"""Alternate fresh JoltCAD processes from two trusted builds on identical design briefs."""
import argparse
from pathlib import Path
import sys
from types import SimpleNamespace

# Use the registered measurements, clocks and validation without copying them.
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "comparison"))
from common import GATES, LIMIT, fresh_dir, save  # noqa: E402
from evaluation import bounded, select_fixtures  # noqa: E402
from measure import compile_resident, digest_file, host, identify, plan, run_case  # noqa: E402
from statistics_report import gate, summarize  # noqa: E402


def run(opts):
    names = select_fixtures(opts.fixtures)
    trials = opts.trials or min(LIMIT["max_trials"], 512 // len(names))
    if trials * len(names) > 512:
        raise ValueError("reduce the number of trials to fit 512 observations per build and block")
    engines = {"baseline": opts.before.resolve(strict=True),
               "candidate": opts.after.resolve(strict=True)}
    meta = {tag: identify("joltcad", binary, archive) for (tag, binary), archive in
            zip(engines.items(), (opts.before_archive, opts.after_archive), strict=True)}
    output = fresh_dir(opts.out)
    args = SimpleNamespace(timeout=LIMIT["stage_seconds"], review=False,
                           require_labels=False, warm=opts.warm)
    manifests, blocks, runners, libraries = {}, [], {}, {}
    machine = host()
    if opts.warm:
        for tag, deps in zip(engines, (opts.before_deps, opts.after_deps), strict=True):
            lib = engines[tag].with_name("libjoltcad.rlib")
            runners[tag] = compile_resident(fresh_dir(output / tag), lib, deps or lib.parent)
            libraries[tag] = digest_file(lib)
    for block in range(opts.blocks):
        root = fresh_dir(output / f"block-{block + 1}")
        observations = {tag: [] for tag in engines}
        expected = {tag: {} for tag in engines}
        used = dict.fromkeys(engines, 0)
        for tag in engines:
            folder = fresh_dir(root / tag)
            info = plan(folder, names, 400)
            info.update(host=machine, engines={"joltcad": meta[tag]}, trials=trials,
                        routes=["model"], warm=args.warm, review=False, require_labels=False,
                        timeout_seconds=args.timeout)
            if args.warm:
                info["library_sha256"] = libraries[tag]
            manifests[tag] = info
            save(folder / "plan.json", info)
        for n in range(trials):
            for index, name in enumerate(names):
                for tag in (reversed(engines) if (n + index + block) % 2 else engines):
                    if used[tag] >= LIMIT["max_output_bytes"]:
                        raise ValueError("output budget reached, previous observations preserved")
                    row = run_case(root / tag, name, "joltcad", "model", n + 1, 1,
                                   {"joltcad": engines[tag]}, args, runners.get(tag), expected[tag])
                    observations[tag].append(row)
                    used[tag] += row["retained_bytes"]
        builds = {}
        for tag in engines:
            folder = root / tag
            builds[tag] = {"plan": manifests[tag], "observations": observations[tag]}
            save(folder / "results.json", builds[tag])
            save(folder / "summary.json", summarize(builds[tag]))
        report = gate(builds["candidate"], builds["baseline"])
        save(root / "gate.json", report)
        blocks.append(report)
        print(root.name, "failed comparisons", report["failures"], flush=True)
    save(output / "blocks.json", blocks)
    if any(b["failures"] for b in blocks):
        raise SystemExit(1)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("before", "after", "out", "--before-archive", "--after-archive",
                 "--before-deps", "--after-deps"):
        parser.add_argument(name, type=Path)
    parser.add_argument("--fixtures", default="switch")
    parser.add_argument("--blocks", type=bounded(1, 4), default=4)
    parser.add_argument("--trials", type=bounded(GATES["p95_min_successes"], LIMIT["max_trials"]))
    parser.add_argument("--warm", type=bounded(GATES["p95_min_successes"], 100), default=0,
                        help="optional block per tool and case, using a sibling libjoltcad.rlib")
    run(parser.parse_args())
