#!/usr/bin/env python3
"""JoltCAD optional offline precision CLI. Only the isolated worker imports the CAD stack."""
import argparse
import json
import os
import shutil
import stat
import subprocess
import sys
import tempfile
from pathlib import Path

# Resolve the package beside this script even under Python -I or a different working directory.
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from precision.common import UNITS, Rejected, dump, require
from precision.example import LINK

OUTPUTS = ("step", "drawing", "3mf", "glb", "jolt")
LIMITS = {".json": 4, ".step": 32, ".stp": 32, ".stl": 32, ".glb": 32}


def options():
    parser = argparse.ArgumentParser(
        description="Optional exact solid and mesh-derivative tools. All processing is local.",
        epilog="See docs/precision.md for installation and the JSON schema. Existing outputs are refused.",
        allow_abbrev=False)
    cmds = parser.add_subparsers(dest="command", metavar="COMMAND", required=True)
    demo = cmds.add_parser("example", help="write a dimension-driven example without CAD dependencies")
    demo.add_argument("file", type=Path, help="new .json file")
    for command, help_text in [
        ("solve", "solve sketches in a design and report DOF and conflicting IDs"),
        ("inspect", "measure a JSON design or a self-contained STEP file"),
        ("build", "export a JSON design or STEP file to a new directory"),
        ("print", "prepare a mesh-only GLB or STL print derivative in a new directory")]:
        cmd = cmds.add_parser(command, help=help_text, description=help_text, allow_abbrev=False)
        cmd.add_argument("source", type=Path)
        if command != "print":
            cmd.add_argument("--set", dest="overrides", action="append", default=[], metavar="NAME=VALUE",
                             help="override a numeric JSON parameter (repeatable)")
        if command in ("inspect", "build"):
            cmd.add_argument("--suppress", action="append", default=[], metavar="PART.FEATURE",
                             help="skip a feature during JSON replay (repeatable)")
            cmd.add_argument("--queries", type=Path, help="additional JSON measurement dictionary")
            cmd.add_argument("--tolerance-mm", type=float, help="STEP input tolerance in mm (default 0.0001)")
        if command in ("build", "print"):
            cmd.add_argument("output", type=Path, help="new directory, parent must already exist")
            cmd.add_argument("--up", choices=["auto", "x", "y", "z", "-x", "-y", "-z"], default="z",
                             help="build direction, auto compares the six axes. Use --up=-z for negative axes")
            cmd.add_argument("--overhang", type=float, default=45., help="degrees from vertical (default 45)")
        if command == "build":
            cmd.add_argument("--chord-mm", type=float, default=.03, help="absolute mesh deflection (default .03)")
            cmd.add_argument("--angle-deg", type=float, default=12., help="mesh angular deflection (default 12)")
            cmd.add_argument("--only", nargs="+", choices=OUTPUTS, default=OUTPUTS,
                             help="choose outputs, default all. JSON report and CSV BOM always included")
        if command == "print":
            cmd.add_argument("--unit", choices=UNITS, help="required for STL, GLB declares metres")
            cmd.add_argument("--repair", action="store_true",
                             help="repair winding, duplicates and small gaps in a copy, keep source bytes")
    cmds.add_parser("selftest", help="exercise the kernel, constraints, STEP and 3MF in a temporary directory")
    return parser.parse_args()


def stage_input(path, dest, allowed):
    suffix = path.suffix.lower()
    require(suffix in allowed, f"expected input {' or '.join(allowed)}")
    limit = LIMITS[suffix] * 1024**2
    info = path.stat()
    require(stat.S_ISREG(info.st_mode) and 0 < info.st_size <= limit,
            f"input must be a nonempty regular file up to {LIMITS[suffix]} MiB")
    with path.open("rb") as f:
        data = f.read(limit + 1)
    require(len(data) <= limit, "input grew while reading")
    dest.write_bytes(data)


def publish(stage, destination):
    # An exclusive mkdir and exclusive files avoid rename-over-empty-dir semantics
    # and do not permit an accidental merge into an existing project.
    destination.mkdir()
    created = []
    try:
        for item in sorted(stage.iterdir()):
            require(item.is_file() and not item.is_symlink(), "unexpected staged output")
            path = destination / item.name
            with item.open("rb") as src, path.open("xb") as dest:
                created.append(path)
                shutil.copyfileobj(src, dest)
    except BaseException:
        for path in created:
            path.unlink(missing_ok=True)
        destination.rmdir()
        raise
    return [path.name for path in created]


def invoke(args):
    if args.command == "example":
        require(args.file.suffix.lower() == ".json", "example requires a new .json file")
        with args.file.open("x", encoding="utf-8", newline="\n") as dest:
            dest.write(dump(LINK))
        return {"ok": True, "file": str(args.file)}
    destination = getattr(args, "output", None)
    if destination:
        require(not os.path.lexists(destination), f"output already exists: {destination}")
        require(destination.parent.is_dir(), "output parent must exist")
    config = {k: v for k, v in vars(args).items() if k not in ("source", "output", "queries")}
    with tempfile.TemporaryDirectory(prefix="joltcad-precision-") as tmp:
        work = Path(tmp)
        stage = work / "artifacts"
        stage.mkdir()
        if hasattr(args, "source"):
            types = {"solve": [".json"], "print": [".glb", ".stl"]}.get(args.command, [".json", ".step", ".stp"])
            config["source"] = "source" + args.source.suffix.lower()
            stage_input(args.source, work / config["source"], types)
        if getattr(args, "queries", None):
            stage_input(args.queries, work / "queries.json", [".json"])
        (work / "request.json").write_text(dump(config), encoding="utf-8")
        env = {**os.environ, "OPENBLAS_NUM_THREADS": "1", "OMP_NUM_THREADS": "1", "MKL_NUM_THREADS": "1",
               "NUMEXPR_NUM_THREADS": "1", "TBB_NUM_THREADS": "1"}
        # Native kernel failures cannot modify the caller's files. A bounded child
        # also keeps native progress messages off the JSON channel.
        worker = subprocess.run([sys.executable, "-I", "-B", str(HERE / "precision" / "worker.py")],
                                cwd=work, env=env, timeout=180, check=False, stdin=subprocess.DEVNULL,
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        response = work / "response.json"
        require(worker.returncode == 0 and response.is_file(),
                f"precision worker failed (exit {worker.returncode}), no output published")
        data = json.loads(response.read_text(encoding="utf-8"))
        if not data["ok"]:
            raise Rejected(data.pop("error"), **data)
        if destination:
            data["files"] = publish(stage, destination)
            data["output"] = str(destination)
        return data


def main():
    args = options()
    try:
        sys.stdout.write(dump(invoke(args)))
    except (OSError, ValueError, subprocess.TimeoutExpired) as exc:
        why = "worker exceeded 180 seconds" if isinstance(exc, subprocess.TimeoutExpired) else str(exc)
        sys.stderr.write(dump({"ok": False, "error": why, **getattr(exc, "details", {})}))
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
