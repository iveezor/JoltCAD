"""Fresh, isolated, alternating paired trials. Never forward task text or arbitrary scripts."""
import hashlib
import os
import platform
import re
import shutil
import signal
import struct
import subprocess
import sys
import tempfile
import threading
import zlib
from functools import lru_cache
from pathlib import Path
from time import perf_counter_ns

from common import (
    HERE,
    LIMIT,
    PROTOCOL,
    canonical,
    check,
    fresh_dir,
    load,
    save,
    sha,
)
from fixtures import fixture, jolt
from validate import audit, png, revision

WORKER = HERE/"blender_worker.py"
HELPERS = {
    "model": [], "native": [],
    "shared": ["blender_worker.py:stage (identical Cycles stage after GLB import)"],
    "helper": ["blender_worker.py:stage (identical Cycles stage after GLB import)",
               "blender_worker.py:stage(helper=True) (signal emission and local accent light)"],
}
CLOCKS = ("prompt_to_preview", "edit_to_accepted", "generator_to_model", "generator_to_image")


@lru_cache(maxsize=1)
def gnu_time():
    """A small fork parent prevents Python RSS from becoming every short-lived child's floor."""
    path = Path("/usr/bin/time")
    if sys.platform.startswith("linux") and path.is_file():
        probe = subprocess.run([path, "--version"], capture_output=True, timeout=5, check=False)
        if probe.returncode == 0 and b"GNU Time" in probe.stdout:
            return path
    return None


def host():
    cpu = platform.processor()
    if sys.platform.startswith("linux") and Path("/proc/cpuinfo").is_file():
        lines = Path("/proc/cpuinfo").read_text().splitlines()
        cpu = next((x.partition(":")[2].strip() for x in lines if x.startswith("model name")), cpu)
    return dict(os=platform.platform(), arch=platform.machine(), cpu=cpu, logical_cpus=os.cpu_count(),
                machine=sha(platform.node().encode())[:16], python=platform.python_version(),
                resource_probe="GNU time (%M, %O)" if gnu_time() else None)


def digest_file(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def environment():
    env = dict(os.environ)
    for key in ("PYTHONPATH", "PYTHONHOME", "PYTHONSTARTUP", "BLENDER_USER_SCRIPTS",
                "BLENDER_SYSTEM_SCRIPTS", "BLENDER_USER_CONFIG", "BLENDER_USER_EXTENSIONS"):
        env.pop(key, None)
    threads = str(LIMIT["threads"])
    env.update(JOLTCAD_NO_UPDATE="1", JOLTCAD_NO_DESKTOP="1", JOLTCAD_GPU="off", JOLTCAD_TIMINGS="off",
               RAYON_NUM_THREADS=threads, OPENBLAS_NUM_THREADS=threads, OMP_NUM_THREADS=threads,
               PYTHONNOUSERSITE="1", PYTHONHASHSEED="0")
    return env


def identify(tool, path, archive=None):
    # Do not resolve an applet symlink such as /snap/bin/blender to the snap dispatcher.
    path = path.absolute()
    check(path.is_file() and os.access(path, os.X_OK), f"expected executable for {tool}")
    with path.open("rb") as stream:
        magic = stream.read(4)
    check(magic[:2] == b"MZ" or magic in (b"\x7fELF", b"\xcf\xfa\xed\xfe", b"\xfe\xed\xfa\xcf",
                                         b"\xca\xfe\xba\xbe", b"\xca\xfe\xba\xbf"),
          f"pass the trusted native {tool} executable, not a script or command")
    p = subprocess.run([path, "--version"], stdin=subprocess.DEVNULL, capture_output=True,
                       timeout=15, env=environment(), check=True)
    version = p.stdout.decode(errors="replace").splitlines()[0]
    check(version.lower().startswith(tool+" "), f"unexpected {tool} version signature")
    if archive:
        check(archive.is_file() and not archive.is_symlink(), "expected a local release archive")
    # A multiplexer size would describe the launcher and must not pass as the application size.
    launcher = path.resolve().name.lower() == "snap"
    return dict(version=version, executable_sha256=digest_file(path),
                binary_bytes=None if launcher else path.stat().st_size, snap_launcher=launcher,
                download_bytes=archive.stat().st_size if archive else None,
                archive_sha256=digest_file(archive) if archive else None)


def compile_resident(root, library, dependencies):
    check(library.name == "libjoltcad.rlib" and library.is_file(), "expected matching libjoltcad.rlib")
    rustc = shutil.which("rustc")
    check(rustc, "rustc is needed only for --warm with a release library")
    output = root/("resident.exe" if os.name == "nt" else "resident")
    deps = [dependencies/"deps", *sorted((dependencies/"build").glob("*/*/out"))]
    paths = [p for p in deps if p.is_dir()]
    check(0 < len(paths) <= 2048, "supply the release dependency directory with --rust-deps")
    cmd = [rustc, "--edition=2024", "-O", HERE/"resident.rs",
           "--extern", f"joltcad={library.absolute()}", "-o", output]
    for path in paths:
        cmd.extend(("-L", f"dependency={path.absolute()}"))
    options = [str(x) for x in cmd[1:]]
    check(not any("\n" in x or "\r" in x for x in options), "unexpected newline in compiler path")
    save(root/"resident-build.args", "\n".join(options)+"\n")
    with (root/"resident-build.log").open("xb") as log:
        result = subprocess.run([rustc, "@"+str(root/"resident-build.args")], stdout=log,
                                stderr=subprocess.STDOUT, timeout=120, check=False,
                                stdin=subprocess.DEVNULL, env=environment())
    check(result.returncode == 0, "resident compilation failed, see resident-build.log")
    return output


def process(args, folder, stage, log, seconds):
    """Enforce a per-child wall deadline and retain evidence, including failed stages."""
    file = folder/(stage+".log")
    timed_out = threading.Event()
    peak, writes = None, None
    with file.open("xb") as out, tempfile.TemporaryDirectory(dir=folder) as scratch:
        counters = Path(scratch)/"usage"
        timer_path = gnu_time()
        if timer_path:
            args = [timer_path, "-f", "%M %O", "-o", counters, "--", *args]
        env = environment()
        start = perf_counter_ns()
        with subprocess.Popen(args, cwd=folder, env=env, stdin=subprocess.DEVNULL,
                              stdout=out, stderr=subprocess.STDOUT,
                              start_new_session=os.name == "posix") as child:
            def expire():
                try:
                    if os.name == "posix":
                        os.killpg(child.pid, signal.SIGKILL)
                    else:
                        child.kill()
                    timed_out.set()
                except ProcessLookupError:
                    pass
            watchdog = threading.Timer(seconds, expire)
            watchdog.daemon = True
            watchdog.start()
            try:
                child.wait()
            except BaseException:
                expire()
                raise
            finally:
                stop = perf_counter_ns()
                watchdog.cancel()
                watchdog.join()
        if timer_path and counters.is_file() and counters.stat().st_size:
            counts = counters.read_text(encoding="ascii", errors="replace").splitlines()[-1].split()
            if len(counts) == 2 and all(v.isdigit() for v in counts):
                peak = int(counts[0])*1024 or None
                writes = int(counts[1])*512
    log[stage] = dict(milliseconds=(stop-start)/1e6, exit_code=child.returncode,
                      peak_ram_bytes=peak, disk_write_bytes=writes, timeout=timed_out.is_set() or stop-start > seconds*1e9)
    if timed_out.is_set() or stop-start > seconds*1e9:
        raise TimeoutError(f"{stage} exceeded {seconds}s")
    if child.returncode:
        with file.open("rb") as stream:
            stream.seek(max(0, file.stat().st_size-4096))
            errors = stream.read().decode(errors="replace").splitlines()
        reason = next((x for x in reversed(errors) if "Error:" in x and "script failed" not in x), "")
        raise ValueError(f"{stage} exited {child.returncode}, see {stage}.log. {reason[:300]}")
    check(peak is None or peak <= LIMIT["peak_rss_bytes"], f"{stage} exceeded the per-process RAM budget")
    with file.open("rb") as stream:
        stream.seek(max(0, file.stat().st_size-4096))
        return stream.read().decode(errors="replace")


def plan(root, names, width):
    sheets = {}
    for name in names:
        sheet = fixture(name, width)
        directory = fresh_dir(root/"cases"/name)
        source, edit = jolt(sheet)
        save(directory/"reference.json", sheet)
        save(directory/"design.jolt", source)
        save(directory/"edit.jolt", edit)
        sheets[name] = dict(reference_sha256=sha(canonical(sheet)), jolt_sha256=sha(source.encode()),
                            edit_sha256=sha(edit.encode()), category=sheet["category"], split=sheet["split"],
                            motion=bool(sheet["rig"]))
    save(root/"protocol.json", PROTOCOL)
    return dict(schema=PROTOCOL["schema"], protocol_sha256=sha(canonical(PROTOCOL)), cases=sheets,
                validation="Unmodified GLB contract and optional independent Blender import; "
                           "clay, grazing, profile and motion plates are external diagnostics.",
                size=[width, width*4//5], model="none (scripted replay)", retries=LIMIT["retries"],
                helpers=HELPERS, harness={p.name: digest_file(p) for p in
                    [HERE/"fixtures.py", HERE/"measure.py", HERE/"validate.py", WORKER, HERE/"resident.rs"]})


def picture_files(sheet):
    return ["lit.png", "clay.png", "profile.png", "grazing.png"] + (
        [f"motion-{i:02}.png" for i in range(12)] if sheet["rig"] else [])


def case_dir(root, brief, route, trial, tool):
    return root/"runs"/brief/route/f"{trial:03}"/tool


def run_case(root, name, tool, route, trial, order, engines, args, resident, expected):
    folder = fresh_dir(case_dir(root, name, route, trial, tool))
    spec = root/"cases"/name
    sheet = load(spec/"reference.json")
    glb_args = ["beat"] if sheet["rig"] else []
    review = args.review and trial == 1 and route != "model"
    clocks = dict.fromkeys(CLOCKS)
    steps, quality = {}, {}
    record = dict(brief=name, route=route, tool=tool, trial=trial, order=order, helpers=HELPERS[route],
                  status="failed", queue_ms=0, remote_calls=0, remote_ms=0, cache_hits=None, retries=0,
                  manual_fixes=0, edits=sum(map(len, sheet["edit"].values())), clocks_ms=clocks,
                  quality=quality, processes=steps, resident=[], pictures={})

    def call(stage, *argv):
        return process(list(argv), folder, stage, steps, args.timeout)

    def blender(mode, option=route):
        text = call(mode, engines["blender"], "--background", "--factory-startup", "--disable-autoexec",
                    "--offline-mode", "--threads", str(LIMIT["threads"]), "--python-exit-code", "1",
                    "-P", WORKER, "--", mode, spec/"reference.json", folder, option)
        check(f"COMPARISON_WORKER_OK {mode}" in text, f"Blender did not confirm {mode}")

    def finish_clock(field, started, stages=1):
        clocks[field] = (perf_counter_ns()-started)/1e6
        if clocks[field] > 1000*args.timeout*stages:
            raise TimeoutError(f"{field} exceeded the equal wall-time budget")

    jolt_bin = engines["joltcad"]
    start = perf_counter_ns()
    try:
        if tool == "joltcad":
            receipt = call("create", jolt_bin, "build", "original.forge", spec/"design.jolt")
            match = re.search(r"created_rev=([a-f0-9]+)\b", receipt)
            check(match, "missing initial revision")
            rev = match.group(1)
            call("export", jolt_bin, "export", "original.forge", "original.glb", *glb_args)
        else:
            blender("create")
        finish_clock("generator_to_model", start)
        if route != "model":
            if tool == "joltcad" and route == "native":
                call("finish", jolt_bin, "render", "original.forge", "lit.png", "hero")
            else:
                blender("finish")
            finish_clock("generator_to_image", start, 2)
            png(folder/"lit.png", sheet["size"])
        before = audit(folder/"original.glb", sheet, layout=folder/"uv.svg" if trial == 1 else None)
        quality["original"] = {k: v for k, v in before.items() if k != "parts"}
        if tool == "joltcad":
            call("reopen", jolt_bin, "run", "original.forge", "stats")
        else:
            blender("reopen")
        # Approval is the automatic contract check above. Preserve the approved source.
        edit_start = perf_counter_ns()
        if tool == "joltcad":
            with (folder/"revised.forge").open("xb") as out:
                out.write((folder/"original.forge").read_bytes())
            receipt = call("edit", jolt_bin, "run", "revised.forge", "--rev", rev,
                           (spec/"edit.jolt").read_text(encoding="utf-8"))
            match = re.search(r"rev=([a-f0-9]+)\b", receipt)
            check(match and match.group(1) != rev, "revision guard failed")
            record["revisions"] = [rev, match.group(1)]
            call("reexport", jolt_bin, "export", "revised.forge", "revised.glb", *glb_args)
        else:
            blender("edit")
        after = audit(folder/"revised.glb", sheet, revised=True)
        quality["revised"] = {k: v for k, v in after.items() if k != "parts"}
        quality["revision"] = revision(before, after, sheet)
        check(quality["revision"]["passed"], "revision changed protected data or missed a requested edit")
        finish_clock("edit_to_accepted", edit_start)
        quality["import"] = None
        if "blender" in engines:
            blender("plates" if review else "verify")
            imports = load(folder/"import.json")
            for state in ("original", "revised"):
                check(all(imports[state][field] == quality[state][field] for field in ("meshes", "triangles")),
                      "import changed rendered topology")
            quality["import"] = imports
        if review:
            for file in picture_files(sheet):
                record["pictures"][file] = sha(png(folder/file, sheet["size"]))
        if args.require_labels:
            check(before["material_labels"] and after["material_labels"], "required GLB material names missing")
        if trial == 1 and args.warm:
            if tool == "joltcad":
                call("resident", resident, folder, spec/"edit.jolt", str(args.warm), *glb_args)
            else:
                blender("resident", str(args.warm))
            warm = load(folder/"resident.json")
            check(len(warm) == args.warm, "resident sample count changed")
            record["resident"] = warm
        fingerprints = (before["sha256"], after["sha256"])
        check(expected.setdefault((name, tool), fingerprints) == fingerprints,
              "original or revised GLB changed between cold runs or finishing routes")
        record["status"] = "ok"
    except (OSError, ValueError, KeyError, TypeError, IndexError, OverflowError, struct.error, zlib.error) as exc:
        record["status"] = "timeout" if isinstance(exc, TimeoutError) else "failed"
        record["error"] = str(exc)[:1024]
    record["elapsed_ms"] = (perf_counter_ns()-start)/1e6
    work = [v for k,v in steps.items() if k not in ("verify", "plates", "resident")]
    peaks = [v["peak_ram_bytes"] for v in work if v["peak_ram_bytes"] is not None]
    writes = [v["disk_write_bytes"] for v in work]
    record["retained_bytes"] = sum(p.stat().st_size for p in folder.iterdir() if p.is_file())
    record["resources"] = dict(peak_ram_bytes=max(peaks, default=None), peak_vram_bytes=None,
                               reopen_ram_bytes=steps.get("reopen", {}).get("peak_ram_bytes"),
                               disk_write_bytes=sum(writes) if writes and None not in writes else None,
                               tokens_per_accepted_asset=None,
                               output_bytes=sum(p.stat().st_size for p in folder.iterdir()
                                                if p.suffix in (".forge", ".blend", ".glb") or p.name == "lit.png"))
    save(folder/"observation.json", record)
    return record


def run(root, names, routes, args):
    engines = {"joltcad": args.joltcad.absolute()}
    if args.blender:
        engines["blender"] = args.blender.absolute()
    metadata = {tool: identify(tool, path, getattr(args, tool+"_archive")) for tool, path in engines.items()}
    manifest = plan(root, names, args.width)
    manifest.update(host=host(), engines=metadata, trials=args.trials, routes=routes, warm=args.warm,
                    review=args.review, timeout_seconds=args.timeout, require_labels=args.require_labels)
    resident = None
    if args.warm:
        resident = compile_resident(root, args.joltcad_lib, args.rust_deps or args.joltcad_lib.parent)
        manifest["library_sha256"] = digest_file(args.joltcad_lib)
    save(root/"plan.json", manifest)
    rows, total, expected = [], 0, {}
    for trial in range(1, args.trials+1):
        for i, name in enumerate(names):
            for j, route in enumerate(routes):
                order = list(engines)
                if (trial+i+j)%2 == 0:
                    order.reverse()
                for position, tool in enumerate(order):
                    if total > LIMIT["max_output_bytes"]:
                        raise ValueError("output limit reached, previous observations preserved")
                    row = run_case(root, name, tool, route, trial, position+1, engines, args, resident, expected)
                    rows.append(row)
                    total += row["retained_bytes"]
                    print(f"{name}/{route} pair {trial}/{args.trials} {tool} {row['status']} "
                          f"{row.get('error', '')}".rstrip(), file=sys.stderr, flush=True)
    result = dict(plan=manifest, observations=rows)
    save(root/"results.json", result)
    return result
