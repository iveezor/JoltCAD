#!/usr/bin/env python3
"""Offline JoltCAD evaluation. See docs/evaluation.md for the preregistered protocol."""
import argparse
import csv
import json
import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

# Keep the optional entry point runnable under python -I as well as from a source checkout.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import blind
import measure
from common import GATES, LIMIT, PROTOCOL, check, fresh_dir, load, save
from fixtures import BUILDERS
from statistics_report import distribution, gate, phases, summarize, traces


def selections(value, choices, groups):
    names = groups.get(value, value.split(","))
    check(names and len(set(names)) == len(names) and all(name in choices for name in names),
          f"choose distinct entries from {', '.join([*groups, *choices])}")
    return names


def select_fixtures(value):
    dev = list(PROTOCOL["development_only"])
    return selections(value, BUILDERS, dict(all=list(BUILDERS), development=dev,
                                            heldout=[k for k in BUILDERS if k not in dev]))


def bounded(low, high):
    def parse(text):
        value = int(text)
        if not low <= value <= high:
            raise argparse.ArgumentTypeError(f"expected {low} to {high}")
        return value
    return parse


def cli():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    sub = parser.add_subparsers(dest="command", required=True)
    def command(key, description, folder=False):
        p = sub.add_parser(key, help=description, description=description, allow_abbrev=False)
        p.add_argument("--out", type=Path, required=True, metavar="NEW_DIR" if folder else "NEW.json",
                       help="unused output path, never replaced")
        return p
    plan = command("plan", "Write reference sheets and replayable original and revision .jolt files.", True)
    run = command("run", "Measure trusted native executables on fresh built-in cases.", True)
    for p in (plan, run):
        p.add_argument("--fixtures", default="all" if p == plan else "switch", metavar="NAMES",
                       help="all, development, heldout, or comma-separated names from "+", ".join(BUILDERS))
        p.add_argument("--width", type=bounded(128, LIMIT["max_resolution"]), default=400,
                       help="image width, height is floor(4 × width / 5), default 400")
    run.add_argument("--joltcad", type=Path, required=True, help="trusted release binary, not a shell launcher")
    run.add_argument("--blender", type=Path, help="trusted Blender 5.x binary for paired trials and import checks")
    for tool in ("joltcad", "blender"):
        run.add_argument(f"--{tool}-archive", type=Path, help="optional local release archive to measure download bytes")
    run.add_argument("--trials", type=bounded(1, LIMIT["max_trials"]), default=1,
                     help="fresh repetitions per arm and task, default 1 for a smoke run")
    run.add_argument("--routes", default="model",
                     help="model (default), native, shared, helper, comma-separated list, or all for all image routes")
    run.add_argument("--review", action="store_true", help="save additional matched views for blind review on trial 1")
    run.add_argument("--require-labels", action="store_true", help="fail when native GLB material names are missing")
    run.add_argument("--timeout", type=bounded(1, LIMIT["stage_seconds"]), default=LIMIT["stage_seconds"],
                     help="same per-stage deadline in seconds for both tools")
    run.add_argument("--warm", type=bounded(0, 100), default=0, help="resident repetitions per task after two warmups")
    run.add_argument("--joltcad-lib", type=Path, help="matching release libjoltcad.rlib, required only for --warm")
    run.add_argument("--rust-deps", type=Path, help="release directory containing deps or build, defaults beside library")
    for key, description in (("summarize", "Recheck observations and publish per-task JSON."),
                             ("gate", "Check matched speed, footprint and correctness budgets."),
                             ("clocks", "Summarize externally observed joltcad.clocks.v1 endpoint timestamps."),
                             ("phases", "Read a JoltCAD v1 timings.jsonl offline, without estimating prompt time.")):
        p = command(key, description)
        p.add_argument("--input", required=True, type=Path, metavar={
            "phases": "TIMINGS.jsonl", "clocks": "TRACE.json", "gate": "RESULTS_OR_TRACE.json"
        }.get(key, "RESULTS.json"))
        if key == "gate":
            p.add_argument("--baseline", required=True, type=Path,
                           help="same-host baseline results.json or matched client trace with controls")
            p.add_argument("--require-all", action="store_true", help="block unmeasured resource and tail metrics too")
        if key == "clocks":
            p.add_argument("--fail-on-error", action="store_true",
                           help="return status 1 for any failed, timed-out or abandoned attempt or native helper")
    packet = command("blind", "Make independent offline HTML and CSV packets. Keep private/key.json separate.", True)
    source = packet.add_mutually_exclusive_group(required=True)
    source.add_argument("--run", type=Path, help="folder from a paired run with --review")
    source.add_argument("--study", type=Path, help="local joltcad.visual.v1 or joltcad.detail.v1 study file")
    packet.add_argument("--reviewers", type=bounded(1, 20), default=3)
    packet.add_argument("--route", choices=["native", "shared", "helper"], default="shared")
    packet.add_argument("--seed", type=bounded(0, 2**64-1), help="private reproducibility seed, random by default")
    score = command("score", "Score completed ballots by brief. No ballots gives an explicit pending report.")
    score.add_argument("--key", required=True, type=Path)
    score.add_argument("--ratings", type=Path, nargs="+", default=[], help="one complete CSV per reviewer")
    score.add_argument("--independent", action="store_true",
                       help="attest independent raters and independently sampled briefs under matched controls")
    sub.add_parser("self-test", aliases=["selftest"],
                   help="exercise fixture, trace and overwrite guards in a temporary folder")
    return parser


def self_test():
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        manifest = measure.plan(root, list(BUILDERS), 320)
        check(len(manifest["cases"]) == len(BUILDERS), "fixture count")
        check(load(root/"protocol.json") == PROTOCOL, "protocol changed")
        count = GATES["p95_min_successes"]
        check(distribution(range(count-1))["p95"] is None and distribution(range(1, count+1))["p95"] == 19,
              "unsupported percentile")
        item = dict(id="local", brief="sample", category="test", tool="joltcad", route="model",
                    status="ok", timestamps_ns=dict(generator=0, portable_model=9_000_000), helpers=[],
                    queue_ns=0, remote_ns=[], cache_hits=0)
        report = traces(dict(schema="joltcad.clocks.v1", observations=[item]))["tasks"][0]
        check(report["clocks_ms"]["prompt_to_preview"]["n"] == 0 and
              report["clocks_ms"]["generator_to_model"]["median"] == 9, "cross-clock contamination")
        try:
            save(root/"protocol.json", {})
        except FileExistsError:
            pass
        else:
            raise ValueError("overwrote protocol")
    return dict(self_test="passed", fixtures=len(BUILDERS))


def execute(args):
    op = args.command
    if op in ("self-test", "selftest"):
        return self_test(), True
    if op in ("plan", "run"):
        names = select_fixtures(args.fixtures)
        if op == "plan":
            root = fresh_dir(args.out)
            save(root/"plan.json", measure.plan(root, names, args.width))
            return dict(plan=str(root/"plan.json"), cases=len(names)), True
        routes = selections(args.routes, measure.HELPERS, {"all": ["native", "shared", "helper"]})
        check(args.blender or not (args.review or args.blender_archive or set(routes) & {"shared", "helper"}),
              "provide --blender for paired review, helper or shared finishing")
        check(not args.review or any(route != "model" for route in routes), "--review needs an image route")
        check((args.warm and args.joltcad_lib) or
              (not args.warm and not args.joltcad_lib and not args.rust_deps),
              "use --warm with --joltcad-lib and optionally --rust-deps")
        check(args.trials*len(names)*len(routes)*(2 if args.blender else 1) <= 512,
              "at most 512 observations per run, split into batches by task")
        root = fresh_dir(args.out)
        data = measure.run(root, names, routes, args)
        summary = summarize(data)
        save(root/"summary.json", summary)
        return dict(summary=str(root/"summary.json"), observations=len(data["observations"]),
                    engineering_pass=summary["engineering_pass"]), summary["engineering_pass"]
    if op == "blind":
        root = fresh_dir(args.out)
        n = blind.prepare(args.study or args.run, root, args.route, args.reviewers, args.seed, bool(args.study))
        return dict(packets=str(root/"packets"), briefs=n, reviewers=args.reviewers, responses=0), True
    if op == "score":
        result = blind.score(load(args.key), args.ratings, args.independent)
    elif op == "clocks":
        result = traces(load(args.input))
    elif op == "phases":
        result = phases(args.input)
    elif op == "summarize":
        result = summarize(load(args.input))
    else:
        result = gate(load(args.input), load(args.baseline), args.require_all)
    save(args.out, result)
    passed = result.get("passed", result.get("engineering_pass", True))
    if op == "clocks":
        failed = sum(t["failed"] for t in result["tasks"])
        return dict(report=str(args.out), failed=failed), not (failed and args.fail_on_error)
    return dict(report=str(args.out), success=passed), passed


def main(argv=None):
    args = cli().parse_args(argv)
    try:
        result, passed = execute(args)
    except (ValueError, OSError, KeyError, TypeError, IndexError, OverflowError, RecursionError,
            csv.Error, subprocess.SubprocessError, struct.error, zlib.error) as exc:
        print(f"evaluation: {str(exc)[:1200]}", file=sys.stderr)
        return 2
    print(json.dumps(result))
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main())
