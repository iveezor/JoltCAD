"""Command-line interface and compact offline integration exercise."""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import struct
import sys
import tempfile
import zipfile

from . import archive, bridge, game, stream, validation
from .common import build, digest, directory, engine, read, require, run, write, write_json
from .editable import Plan
from .formats import SCALES, load


def parser():
    p = argparse.ArgumentParser(
        prog="joltcad interchange",
        allow_abbrev=False,
        description="Offline model conversion, validation, Blender edits, portable projects and game delivery.",
        epilog="Every destination must be new. See docs/interchange.md for installation, limits and examples.",
    )
    commands = p.add_subparsers(dest="command", required=True, metavar="COMMAND")

    def cmd(label, detail, *inputs, output=True, native=False, bpy=False):
        sub = commands.add_parser(label, help=detail, description=detail, allow_abbrev=False)
        for name in inputs:
            sub.add_argument(name, type=Path)
        if output:
            sub.add_argument("output", type=Path, help="new output path in an existing directory")
        if native:
            sub.add_argument(
                "--engine", dest="binary", help="trusted local JoltCAD executable (or JOLTCAD_BIN)"
            )
        if bpy:
            sub.add_argument(
                "--blender",
                dest="blender_path",
                default="blender",
                help="trusted Blender executable, run in a fresh offline background process",
            )
        return sub

    for name, help_text in (
        ("inspect", "Plan an editable import and report losses and acceptance hash"),
        ("import", "Preserve a snapshot and build an approved editable project"),
    ):
        sub = cmd(name, help_text, "source", output=name == "import", native=name == "import")
        sub.add_argument(
            "--units", choices=list(SCALES), default="m", help="source units for OBJ, PLY or STL"
        )
        sub.add_argument(
            "--up", choices=("Y", "Z"), default="Z", help="source up axis for OBJ, PLY or STL"
        )
        sub.add_argument(
            "--shell-mm",
            type=float,
            default=0,
            help="explicit positive inward thickness for open surfaces, default reject",
        )
        sub.add_argument(
            "--cages", action="store_true", help="use current-engine polygon cages, slots and sheets"
        )
        sub.add_argument(
            "--finishes",
            action="store_true",
            help="import current-engine optical materials and emission",
        )
        sub.add_argument(
            "--exact-weights",
            action="store_true",
            help="pin and verify each smooth skin point using current-engine weightbrush",
        )
        if name == "import":
            group = sub.add_mutually_exclusive_group(required=True)
            group.add_argument("--accept", metavar="SHA256", help="copy the reviewed inspect hash")
            group.add_argument("--snapshot-only", action="store_true", help="omit editable conversion")

    sub = cmd(
        "validate",
        "Run the pinned Khronos and glTF Transform checks plus a Blender round trip",
        "source",
        bpy=True,
    )
    sub.add_argument("--against", type=Path, help="also validate and compare this delivery GLB or glTF")
    sub.add_argument(
        "--ranges", type=Path, help="native delivery ranges.json to recover batched source names"
    )
    sub.add_argument(
        "--optimized", action="store_true", help="record expected tessellation deltas separately"
    )
    sub.add_argument("--min-iou", type=float, default=0.97, help="minimum silhouette overlap per view")
    sub.add_argument(
        "--max-rmse", type=float, default=0.10, help="maximum normalized diffuse error per view"
    )
    sub.add_argument(
        "--max-position", type=float, default=1e-4, help="delivery bounds tolerance in meters"
    )
    external(sub)

    sub = cmd(
        "bridge",
        "Open a native project in Blender with editable parameters and a revision snapshot",
        "source",
        native=True,
        bpy=True,
    )
    sub.add_argument("--alembic", metavar="CLIP", help="also export and reimport a baked Alembic cache")
    sub = cmd(
        "merge",
        "Reconcile an edited Blender file into a new native recipe, with conflict snapshots",
        "project",
        "edited",
        native=True,
        bpy=True,
    )
    sub.add_argument("--current", type=Path, help="current .jolt or .forge for three-way merge")

    for name, help_text in (
        ("assets", "Audit recipe, model or assembly dependencies without writing"),
        ("pack", "Package immutable project files in a full or incremental ZIP"),
    ):
        sub = cmd(name, help_text, "source", output=name == "pack", native=name == "pack")
        sub.add_argument(
            "--include",
            dest="includes",
            action="append",
            default=[],
            metavar="ROLE=RELATIVE",
            help="also include a thumbnail, reference, license, generated-map or other data",
        )
        sub.add_argument(
            "--relink",
            dest="relinks",
            action="append",
            default=[],
            metavar="RELATIVE=FILE",
            help="supply a dependency from a different local file without editing the original",
        )
        sub.add_argument(
            "--license", dest="license_id", default="NOASSERTION", help="default license notice"
        )
        sub.add_argument(
            "--license-for", dest="licenses", action="append", default=[], metavar="RELATIVE=ID"
        )
        if name == "pack":
            sub.add_argument("--base", type=Path, help="full ZIP whose matching versions may be reused")
            sub.add_argument(
                "--thumbnail", action="store_true", help="render a 320 x 256 native thumbnail"
            )
            sub.add_argument(
                "--bake-maps", action="store_true", help="save evaluated Studio texture sidecars"
            )
    sub = cmd("unpack", "Verify all asset digests and restore to a new directory", "source", native=True)
    sub.add_argument("--base", type=Path, help="matching full ZIP for a delta")
    sub.add_argument(
        "--rebuild", action="store_true", help="build the restored native recipe and export GLB"
    )

    sub = cmd(
        "game",
        "Prepare and verify a detached game bundle with separate clips, colliders and markers",
        "source",
        native=True,
        bpy=True,
    )
    sub.add_argument("--target", choices=list(game.TARGETS), default="studio")
    sub.add_argument(
        "--spec", type=Path, help="data-only JSON settings for budgets, joint limits and proxies"
    )
    sub.add_argument(
        "--rehearsal", action="store_true", help="import a model and collision GLB into a new .blend"
    )
    cmd("game-check", "Reopen and check an existing offline game bundle", "folder", output=False)

    cmd("index", "Build an immutable assembly index from a JSON section list", "source", native=True)
    sub = cmd(
        "load",
        "Load only matching sections and dependencies, measuring cold and warm reads",
        "index_path",
    )
    sub.add_argument("--project", help="match the project ID")
    sub.add_argument(
        "--select", dest="names", action="append", default=[], metavar="ID", help="repeat for a union"
    )
    sub.add_argument(
        "--bounds", dest="visible", type=float, nargs=6, metavar=("X0", "Y0", "Z0", "X1", "Y1", "Z1")
    )
    sub.add_argument("--editable", action="store_true", help="also expand the selected native journals")
    sub.add_argument(
        "--combine", action="store_true", help="build one combined GLB if within delivery limits"
    )
    sub.add_argument("--cache-mib", type=int, default=64, help="process-local LRU capacity, 0..512 MiB")
    sub = cmd(
        "edit",
        "Append a .jolt patch to one section and write a new sibling index",
        "index_path",
        native=True,
    )
    sub.add_argument("--section", dest="key", required=True, help="stable section ID")
    sub.add_argument("--patch", type=Path, required=True, help="data-only .jolt edit commands")
    sub.add_argument(
        "--rev", dest="revision", required=True, help="expected section revision from index or load"
    )

    cmd("example", "Build a local prop, animated hinge, delivery spec and assembly", native=True)
    sub = cmd(
        "selftest",
        "Test engine integration and portability in a temporary directory",
        output=False,
        native=True,
        bpy=True,
    )
    sub.add_argument(
        "--external", action="store_true", help="include Blender, validator and independent reader"
    )
    external(sub)
    return p


def external(sub):
    sub.add_argument("--node", default="node", help="trusted Node executable")
    sub.add_argument(
        "--node-modules",
        dest="modules",
        type=Path,
        default=validation.DEFAULT_MODULES,
        help="trusted directory containing pinned validator and glTF Transform packages",
    )


PROP = """// Static prop with a reflected linked instance
mat shell 34758C .25 .38
box Case .5 .4 .2 .025 2 :shell @.4,0,.1
link Case Mirror @-.4,0,.1
scale Mirror -1 1 1
socket Case top bolt .5 .5 1
require
"""
RIG = """// Moving hinge and fixed prop
mat steel 344155 .9 .22
mat amber F18924 .15 .28
box Arm 1 .2 .2 @.5,0,.6 :steel
origin Arm 0 0 .6
socket Arm grip hold 1 .5 .5
box Base .45 .55 .5 @0,0,.25 :amber
joint Root - 0 0 0
joint Hinge Root 0 0 .6
joint Tip Hinge 1 0 .6
bind Arm Hinge
clip lift 2 loop
track lift Hinge 0,0,0,0 1,0,-60,0
clip lower 1 once
track lower Hinge 0,0,-60,0 1,0,0,0
light Lamp 0 1 2 F0AB00 6 2
particles Embers sparks 0 0 1
lighting studio 16
require
"""


def example(out, binary):
    exe = engine(binary)
    with directory(out) as stage:
        reports = []
        for stem, data in (("Prop", PROP), ("Rig", RIG)):
            scene, check = build(stage, exe, data.encode(), {}, stem)
            run([exe, "export", scene, stage / (stem + ".glb")], stage)
            reports.append(check)
        write_json(
            stage / "Delivery.json",
            {
                "limits": {"Hinge": [[-1, -61, -1], [1, 1, 1]]},
                "proxies": [{"name": "Guard", "source": "Base", "padding": 0.005}],
            },
        )
        write_json(
            stage / "Assembly.json",
            {
                "schema": "joltcad.assembly.v1",
                "sections": [
                    {"id": "Bench", "project": "workshop", "source": "Prop.jolt", "offset": [-2, 0, 0]},
                    {"id": "Lift", "project": "workshop", "source": "Rig.jolt", "offset": [2, 0, 0]},
                ],
            },
        )
        write(stage / "Raise.jolt", "move Case 0 0 .15\n")
    return {"created": str(out), "checks": reports}


def selftest(binary, external=False, **options):
    exe = engine(binary)
    with tempfile.TemporaryDirectory(prefix="jolt-interchange-") as temp:
        work = Path(temp)
        src = work / "Input"
        example(src, exe)
        plan = Plan(load(src / "Rig.glb"))
        dest = work / "Import"
        result = plan.save(dest, plan.report["accept"], binary=exe)
        require(
            result["rebuilt"]["parts"] == 2 and result["rebuilt"]["clips"] == 2, "rig round trip failed"
        )
        package = archive.pack(src / "Rig.jolt", work / "Project.zip")
        restored = archive.unpack(work / "Project.zip", work / "Elsewhere", rebuild=True, binary=exe)
        require(restored["rebuilt"]["sha256"] == digest(read(src / "Rig.glb")), "offline GLB differs")
        game_report = game.deliver(
            src / "Rig.jolt", work / "Game", spec=src / "Delivery.json", binary=exe
        )
        require(game_report["effects"] == 2 and len(game_report["poses"]) == 2, "game check failed")
        index = stream.create(src / "Assembly.json", work / "Store", exe)
        location = work / "Store/Index.json"
        selected = stream.load(location, work / "View", names=["Bench"], editable=True)
        require(len(selected["sections"]) == 1 and selected["warm"]["reads"] == 0, "stream cache failed")
        stream.edit(
            location,
            "Bench",
            src / "Raise.jolt",
            work / "Store/v2.json",
            index["sections"]["Bench"],
            exe,
        )
        report = {
            "pass": True,
            "engine": run([exe, "--version"], work),
            "archive": package["revision"],
            "rig": result["rebuilt"],
            "game": game_report["measurements"],
            "sections": 2,
        }
        if external:
            report["validation"] = validation.validation(
                src / "Rig.glb", work / "Verification", **options
            )
            report["pass"] = report["validation"]["pass"]
        return report


def dispatch(args):
    options = vars(args).copy()
    action = options.pop("command")
    if "output" in options:
        options["out"] = options.pop("output")
    if action in ("inspect", "import"):
        model = load(options.pop("source"), options.pop("units"), options.pop("up"))
        plan = Plan(
            model,
            options.pop("shell_mm"),
            options.pop("cages"),
            options.pop("finishes"),
            options.pop("exact_weights"),
        )
        return plan.report if action == "inspect" else plan.save(**options)
    if action == "assets":
        obj, _, missing = archive.inventory(**options)
        return {"project": obj, "missing": missing, "pass": not missing}
    return {
        "example": example,
        "selftest": selftest,
        "validate": validation.validation,
        "bridge": bridge.checkout,
        "merge": bridge.merge,
        "pack": archive.pack,
        "unpack": archive.unpack,
        "game": game.deliver,
        "game-check": game.verify,
        "index": stream.create,
        "load": stream.load,
        "edit": stream.edit,
    }[action](**options)


def main(argv=None):
    try:
        report = dispatch(parser().parse_args(argv))
        print(json.dumps(report, allow_nan=False, sort_keys=True, indent=2))
        return 0 if report.get("pass", True) else 2
    except (
        OSError,
        ValueError,
        IndexError,
        KeyError,
        OverflowError,
        RecursionError,
        TypeError,
        AttributeError,
        ImportError,
        StopIteration,
        struct.error,
        zipfile.BadZipFile,
    ) as exc:
        print(f"interchange: {exc or type(exc).__name__}", file=sys.stderr)
        return 1
