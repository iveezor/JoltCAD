"""Explicit file and local JSONL transport for Designflow."""

from __future__ import annotations

import argparse
from pathlib import Path
import sqlite3
import sys
from tempfile import TemporaryDirectory

from .graph import SCHEMA, compile_graph, library, migrate
from .native import Engine, read_file
from .session import Session, initialize
from .store import publish
from .values import REQUEST_LIMIT, SOURCE_LIMIT, Error, encoded, identifier, parse, require


def parser():
    p = argparse.ArgumentParser(
        prog="designflow",
        description="JoltCAD design recipes and protected local variants. Python 3.11+.",
        epilog="Writes use the full revision from status. New outputs are exclusive. See docs/designflow.md.",
    )
    p.add_argument(
        "--engine", type=Path, help="trusted JoltCAD CLI binary, defaults to JOLTCAD_BIN or local build"
    )
    p.add_argument("--self-test", action="store_true", help="test the native round trip in temporary files")
    sub = p.add_subparsers(dest="cmd")

    def cmd(name, tip):
        q = sub.add_parser(name, help=tip, description=tip)
        q.add_argument("--engine", type=Path, default=argparse.SUPPRESS, help=argparse.SUPPRESS)
        return q

    def document(name, tip, at=False):
        q = cmd(name, tip)
        q.add_argument("design", type=Path, metavar="DESIGN")
        if at:
            q.add_argument("--branch", default="main")
            q.add_argument("--at", help="branch, checkpoint or full revision")
            q.add_argument("--token", help="opaque winner from propose")
        return q

    cmd("schema", "Print the JSON request vocabulary, limits and feature types.")
    cmd("selftest", "Run native edits, decisions, undo and export in a temporary project.")
    q = cmd("example", "Copy an editable sample recipe to a new JSON file.")
    q.add_argument("name", choices=("guard", "library"))
    q.add_argument("out", type=Path, metavar="NEW.json")
    q = cmd("seal", "Pin reviewed, versioned library entries to content and dependency hashes.")
    q.add_argument("source", type=Path)
    q.add_argument("out", type=Path, metavar="NEW.json")
    q = cmd("init", "Validate a recipe and create a new local design database.")
    q.add_argument("design", type=Path, metavar="NEW.jdesign")
    q.add_argument("source", type=Path, metavar="RECIPE.json")
    q.add_argument(
        "--asset",
        action="append",
        default=[],
        metavar="ID=FILE.png",
        help="embed an explicitly selected fixed-view reference or mask",
    )
    q.add_argument(
        "--library",
        type=Path,
        action="append",
        default=[],
        metavar="FILE.json",
        help="merge the sealed recipes from an explicit local file",
    )
    q = document("run", "Execute a single JSON request. Use - to read UTF-8 JSON on stdin.")
    q.add_argument("request", nargs="?", default='{"op":"status"}')
    q.add_argument("--out", type=Path, help="new output path for a preview or export request")
    q = document("serve", "Read up to 1,024 JSON lines from stdin. One result per line, no network.")
    q.add_argument("--out-dir", type=Path, help="new directory for numbered artifacts")
    q = document("export", "Export a new .jolt, .forge, .glb or .json, or an embedded reference .png.", True)
    q.add_argument("out", type=Path)
    q.add_argument("--asset", help="ID of an embedded reference PNG")
    q.add_argument("--base", help="emit and verify a local .jolt edit against this exact graph revision")
    q = document(
        "preview", "Render a small contact sheet, highlighted mask or explicit full-resolution crop.", True
    )
    q.add_argument("out", type=Path, metavar="NEW.png")
    q.add_argument("--view", required=True, help="frozen camera ID")
    q.add_argument("--compare", help="baseline revision, branch or checkpoint")
    q.add_argument("--role", help="limit the fourth comparison tile to spill on this object role")
    q.add_argument("--mask", nargs="+", help="feature IDs or @exact.object names")
    q.add_argument("--crop", type=int, nargs=4, metavar=("X", "Y", "W", "H"))
    return p


def output(data):
    sys.stdout.buffer.write(encoded(data) + b"\n")
    sys.stdout.buffer.flush()


def example(name):
    return read_file(Path(__file__).with_name(name + ".json"), SOURCE_LIMIT)


def assets(specs):
    result = {}
    size = 0
    for binding in specs:
        name, sep, path = binding.partition("=")
        require(sep and name not in result, "expected a unique ID=FILE.png", "reference")
        result[identifier(name)] = read_file(Path(path), 8 << 20)
        size += len(result[name])
        require(size <= 16 << 20, "reference image limit", "limit")
    return result


def recipe(path, libraries):
    doc = migrate(parse(read_file(path, SOURCE_LIMIT)))
    require(len(libraries) <= 16, "at most 16 library files", "limit")
    for source in libraries:
        data = parse(read_file(source, SOURCE_LIMIT))
        require(isinstance(data, dict) and "recipes" in data, "missing recipes in library file")
        entries = data["recipes"]
        library(entries)
        target = doc.setdefault("recipes", {})
        for key, value in entries.items():
            require(key not in target or target[key] == value, f"conflicting library entry {key}")
            target[key] = value
        require(len(encoded(doc)) <= SOURCE_LIMIT, "combined recipe limit", "limit")
    return doc


def artifact(session, req, dest, raw_size=None):
    operation = req.get("op") if isinstance(req, dict) else None
    save = operation in ("preview", "export")
    require((dest is not None) == save, "an explicit new output is required only for preview/export", "file")
    if save:
        ext = "png" if operation == "preview" else req.get("format")
        require(
            ext in ("png", "json", "glb", "jolt", "forge") and dest.suffix == "." + ext,
            "wrong output file extension",
            "file",
        )
        require(not dest.exists() and not dest.is_symlink(), "output exists", "exists")
    result = session.handle(req, raw_size)
    if result.get("ok") and session.artifact:
        publish(dest, session.artifact[1])
        size = len(encoded(result))
        result["file"] = str(dest)
        session.totals["output_bytes"] += len(encoded(result)) - size
    return result


def failure(exc):
    if isinstance(exc, Error):
        return {"ok": False, "error": exc.detail}
    if isinstance(exc, (OSError, sqlite3.Error)):
        return {"ok": False, "error": {"code": "io", "reason": str(exc)[:300]}}
    return {"ok": False, "error": {"code": "schema", "reason": "invalid data type or structure"}}


INPUT_ERRORS = (
    Error,
    OSError,
    sqlite3.Error,
    ValueError,
    TypeError,
    IndexError,
    KeyError,
    AttributeError,
    ArithmeticError,
    RecursionError,
)


def serve(session, folder):
    if folder:
        folder.mkdir()
    for index in range(1, 1025):
        data = sys.stdin.buffer.readline(REQUEST_LIMIT + 1)
        if not data:
            return
        try:
            req = parse(data, REQUEST_LIMIT)
            dest = None
            if folder and isinstance(req, dict) and req.get("op") in ("preview", "export"):
                ext = "png" if req["op"] == "preview" else req.get("format")
                require(ext in ("png", "json", "glb", "jolt", "forge"), "unknown artifact type")
                dest = folder / f"{index:04d}.{ext}"
            result = artifact(session, req, dest, len(data))
            output(result)
        except INPUT_ERRORS as exc:
            output(failure(exc))
            if len(data) > REQUEST_LIMIT:
                return


def selftest(engine):
    with TemporaryDirectory(prefix="Jolt design test ") as tmp:
        path = Path(tmp) / "Project.jdesign"
        doc = parse(example("guard"))
        start = initialize(path, doc, engine, {})
        session = Session(path, engine)
        try:
            rev = start["rev"]
            wider = session.dispatch({"op": "edit", "rev": rev, "changes": {"set": {"width": "294.8mm"}}})
            require(
                "gem" in wider["changed"] and not {"blade", "grip", "inscription"} & set(wider["rebuilt"]),
                "dependent regeneration failed",
            )
            back = session.dispatch({"op": "undo", "rev": wider["rev"]})
            again = session.dispatch({"op": "redo", "rev": back["rev"]})
            plan = session.dispatch(
                {
                    "op": "propose",
                    "rev": again["rev"],
                    "only": ["gem"],
                    "options": [{"name": "cut", "changes": {"set": {"stone": "39mm"}}}],
                }
            )
            accepted = session.dispatch({"op": "accept", "rev": again["rev"], "token": plan["token"]})
            session.dispatch({"op": "export", "format": "glb"})
            require(session.artifact[1][:4] == b"glTF", "native export failed")
        finally:
            session.close()
        session = Session(path, engine)
        try:
            result = session.dispatch({"op": "verify"})
            require(result["rev"] == accepted["rev"], "reopen failed")
            return {
                "selftest": "passed",
                "objects": result["objects"],
                "triangles": result["triangles"],
                "guard_commands": start["source_bytes"],
                "native_starts": engine.starts,
            }
        finally:
            session.close()


def run(args):
    cmd = "selftest" if args.self_test else args.cmd
    if cmd == "schema":
        return SCHEMA
    if cmd == "example":
        require(args.out.suffix == ".json", "expected a new .json")
        publish(args.out, example(args.name))
        return {"file": str(args.out)}
    if cmd == "seal":
        require(args.out.suffix == ".json", "expected a new .json")
        doc = parse(read_file(args.source, SOURCE_LIMIT))
        require(isinstance(doc, dict) and doc.get("recipes"), "expected a recipes map")
        pins = library(doc["recipes"], seal=True)
        if "features" in doc:
            compile_graph(migrate(doc))
        publish(args.out, encoded(doc) + b"\n")
        return {"file": str(args.out), "pins": pins}
    engine = Engine(args.engine)
    try:
        if cmd == "selftest":
            return selftest(engine)
        if cmd == "init":
            require(args.design.suffix in (".jdesign", ".db"), "use a new .jdesign or .db file")
            return initialize(args.design, recipe(args.source, args.library), engine, assets(args.asset))
        session = Session(args.design, engine)
        try:
            if cmd == "serve":
                serve(session, args.out_dir)
                return None
            if cmd == "run":
                data = (
                    sys.stdin.buffer.read(REQUEST_LIMIT + 1)
                    if args.request == "-"
                    else args.request.encode("utf-8")
                )
                return artifact(session, parse(data, REQUEST_LIMIT), args.out, len(data))
            req = {"op": cmd}
            for k in ("branch", "at", "token", "view", "mask", "compare", "crop", "role", "asset", "base"):
                if getattr(args, k, None) is not None:
                    req[k] = getattr(args, k)
            if cmd == "export":
                req["format"] = args.out.suffix[1:]
            return artifact(session, req, args.out)
        finally:
            session.close()
    finally:
        engine.close()


def main():
    cli = parser()
    args = cli.parse_args()
    if not (args.cmd or args.self_test):
        cli.print_help()
        return 0
    try:
        result = run(args)
        if result is None:
            return 0
        output({"ok": True, **result})
        return 0 if result.get("ok", True) else 2
    except INPUT_ERRORS as exc:
        output(failure(exc))
        return 2
