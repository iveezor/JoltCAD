"""Native-kernel worker for scripts/precision.py. Inputs and outputs live in a private temporary directory."""
import shutil
import sys
from hashlib import sha256
from pathlib import Path

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from precision.common import Rejected, Units, design, dump, load_json, require
from precision.example import LINK

DEST = Path("artifacts")


def bound_native_worker():
    # Hard limits supplement the portable timeout and input/geometry budgets.
    # macOS does not implement RLIMIT_AS in the same manner as Linux.
    if sys.platform.startswith("linux"):
        import resource

        for kind, cap in [(resource.RLIMIT_CORE, 0), (resource.RLIMIT_AS, 6 * 1024**3),
                          (resource.RLIMIT_FSIZE, 128 * 1024**2)]:
            soft, hard = resource.getrlimit(kind)
            if soft == resource.RLIM_INFINITY or soft > cap:
                resource.setrlimit(kind, (cap, hard))


def execute(config):
    import cadquery as cq
    import OCP

    from precision import assembly, drawing, measure, mesh, printable, sketch
    from precision.kernel import replay

    command, source = config["command"], Path(config["source"])
    report = {"ok": True, "source_sha256": sha256(source.read_bytes()).hexdigest(),
              "manufacturing_certified": False}
    if command == "print":
        original = printable.mesh_source(source, config["unit"])
        meshes, changes = printable.prepare_copy(original, config["repair"])
        report.update(representation="mesh only", source_unit=config["unit"] or "m", changes=changes)
        # A byte-for-byte recovery copy is independent of the lossy print mesh.
        shutil.copyfile(source, DEST / source.name)
    else:
        report.update(representation="OCCT B-rep", kernel={"OCP": OCP.__version__, "CadQuery": cq.__version__})
        if source.suffix == ".json":
            require(config.get("tolerance_mm") is None, "set the JSON tolerance in document units")
            doc, units = design(source, config["overrides"])
            sketches, solved = sketch.solve(doc, units)
            report.update(name=doc["name"], source_unit=units.unit, tolerance_mm=units.tol,
                          sketches=solved, parameters=doc.get("parameters", {}))
            if command == "solve":
                require(sketches, "solve needs at least one sketch")
                return report
            parts, history = replay(doc, sketches, units, config["suppress"])
            root = assembly.layout(doc, parts, units)
            report["features"] = history
            queries = doc.get("measurements", {})
        else:
            require(not config["overrides"] and not config["suppress"], "feature edits need a JSON design")
            tol = config["tolerance_mm"]
            units = Units("mm", .0001 if tol is None else tol)
            root, parts, names = assembly.read_step(source, units)
            report.update(name=root.key, source_unit=names, tolerance_mm=units.tol)
            queries = {}
        if Path("queries.json").exists():
            extra = load_json("queries.json")
            require(isinstance(extra, dict) and not queries.keys() & extra.keys(), "duplicate measurement IDs")
            queries.update(extra)
        instances = assembly.instances(root, parts)
        records = {k: {"part": v.part, "transform_mm": v.transform(), **measure.properties(v.body, units.tol)}
                   for k, v in instances.items()}
        report.update(instances=records, assembly=measure.mass_summary(records),
                      measurements=measure.measurements(queries, instances, units))
        report["tolerance_exceeded"] = [key for key, r in records.items() if not r["within_model_tolerance"]]
        if command == "inspect":
            return report
        outputs = config["only"]
        rows = drawing.bom(DEST / "bom.csv", instances)
        if "step" in outputs:
            step = DEST / "model.step"
            assembly.write_step(step, root, parts)
            report["step"] = assembly.round_trip(step, root, instances, units)
        if "drawing" in outputs:
            drawing.sheet(DEST / "drawing.svg", root.key, instances, rows, report["source_sha256"])
        if {"jolt", "glb", "3mf"}.intersection(outputs):
            meshes, details = mesh.tessellate_all(instances, config["chord_mm"], config["angle_deg"])
            report["mesh_derivatives"] = details
            if "glb" in outputs:
                report["glb"] = mesh.glb(DEST / "model.glb", meshes)
            if "jolt" in outputs:
                report["jolt"] = mesh.jolt(DEST / "model.jolt", meshes)
                if "omitted" in report["jolt"] and set(outputs) == {"jolt"}:
                    raise Rejected(report["jolt"]["omitted"])
    if command == "print" or "3mf" in config["only"]:
        prepared, review = printable.print_review(meshes, config["up"], config["overhang"])
        review.update(printable.write_3mf(DEST / "print.3mf", prepared))
        report["print"] = review
    (DEST / "report.json").write_text(dump(report), encoding="utf-8", newline="\n")
    return {"ok": True, "representation": report["representation"], "source_sha256": report["source_sha256"],
            "manufacturing_certified": False, "report": "report.json",
            "tolerance_exceeded": report.get("tolerance_exceeded", [])}


def selftest():
    from math import isclose, pi
    from xml.etree import ElementTree

    from precision.printable import mesh_source
    from precision.sketch import solve

    path = Path("link.json")
    path.write_text(dump(LINK), encoding="utf-8")
    execute({"source": str(path), "command": "build", "only": ["step", "drawing", "3mf", "glb", "jolt"],
             "overrides": ["pitch=40"], "suppress": ["Link.deburr"], "up": "z", "overhang": 45.,
             "chord_mm": .03, "angle_deg": 12.})
    result = load_json(DEST / "report.json")
    expected = (40*16 + pi * (8**2 - 2*3**2)) * 6
    require(isclose(result["instances"]["Link"]["volume_mm3"], expected, rel_tol=1e-9),
            "analytic volume mismatch")
    require(result["sketches"]["outline"]["dof"] == 0 and result["step"]["hierarchy_verified"]
            and result["step"]["face_ids_verified"] and result["print"]["lib3mf_verified"], "self-test failed")
    imported = mesh_source(DEST / "model.glb", None)
    require(imported.is_volume and isclose(imported.extents[0], 56, abs_tol=1e-5), "GLB unit mismatch")
    require((DEST / "model.jolt").read_text(encoding="ascii").startswith("mesh p1_Link "), "missing JoltCAD mesh")
    drawing = ElementTree.parse(DEST / "drawing.svg")
    require(len(drawing.findall(".//{*}g[@class='dim']")) == 6, "incomplete orthographic sheet")
    doc, units = design(path)
    doc["sketches"]["outline"]["constraints"]["clash"] = ["distance", "l", "r", 16]
    try:
        solve(doc, units)
    except Rejected as exc:
        require(set(exc.details.get("conflicts", [])) == {"spacing", "clash"}, "conflict not isolated")
    else:
        raise Rejected("conflict went undetected")
    return {"ok": True, "kernel": result["kernel"], "volume_mm3": expected,
            "checks": ["sketch DOF", "conflicting IDs", "rebuild", "suppression", "analytic volume",
                       "STEP reimport", "SVG", "3MF reimport", "GLB", "JoltCAD mesh"]}


def main():
    try:
        bound_native_worker()
        config = load_json("request.json")
        data = selftest() if config["command"] == "selftest" else execute(config)
        payload = dump(data)
    except ImportError as exc:
        payload = dump({"ok": False, "error": f"Missing optional precision dependencies ({exc}). "
                                             "Use the Python environment described in docs/precision.md."})
    except Exception as exc:  # noqa: BLE001 - normalize all native OCCT exception types at the process boundary
        message = f"missing key or reference {exc}" if isinstance(exc, KeyError) else str(exc)
        payload = dump({"ok": False, "error": message[:1200] or type(exc).__name__,
                        **getattr(exc, "details", {})})
    Path("response.json").write_text(payload, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
