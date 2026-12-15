"""Run the repeatable Sunward Reach comparison in a temporary directory."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import statistics
import subprocess
import tempfile
import tomllib

HERE = Path(__file__).resolve().parent
WARM, N = 2, 5


def capture(*cmd):
    return subprocess.check_output(cmd, text=True).strip()


def fingerprint(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def cpu():
    info = Path("/proc/cpuinfo")
    if info.is_file():
        for line in info.read_text().splitlines():
            if line.startswith("model name"):
                return line.split(":", 1)[-1].strip()
    return platform.processor()


def prepare_binary(repo, folder):
    # Use the manifest when the driver is a registered example. This keeps
    # compile-time fonts, fixtures, shader sources and plugin files available.
    manifest = tomllib.loads((repo / "Cargo.toml").read_text())
    if any(e["name"] == "sunward" for e in manifest.get("example", [])):
        target = repo / "target"
        subprocess.run(["cargo", "build", "--release", "--locked", "--target-dir", target,
                        "--bin", "joltcad", "--example", "sunward"], cwd=repo, check=True)
        return target / "release"
    project = folder / "package"
    for file in ["Cargo.toml", "Cargo.lock", "docs/geometry.md",
                 "docs/studio-import.txt", "scripts/WeldStatic.luau"]:
        (project / file).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(repo / file, project / file)
    shutil.copytree(repo / "src", project / "src")
    (project / "examples").mkdir()
    shutil.copyfile(HERE / "sunward.rs", project / "examples" / "sunward.rs")
    target = folder / "target"
    subprocess.run(["cargo", "build", "--release", "--locked", "--manifest-path",
                    project / "Cargo.toml", "--target-dir", target, "--bin", "joltcad",
                    "--example", "sunward"], check=True)
    return target / "release"


def main(repo, blender, output):
    scene = repo / "examples/sunward/SunwardReach.forge"
    package = tomllib.loads((repo / "Cargo.toml").read_text())["package"]
    data = dict(cpu=cpu(), logical_cpus=os.cpu_count(), platform=platform.platform(),
                rust=capture("rustc", "--version"), joltcad=package["version"],
                scene_sha256=fingerprint(scene), warmups_per_block=WARM, trials_per_block=N,
                scope="Local scripted scene assembly and evaluation, one named object per part. "
                "No AI, startup, file I/O, GLB conversion or rendering.",
                input_joltcad="In-memory .forge instructions to Rust Scene::batch and draws()",
                input_blender="Predecoded arrays to bpy.data meshes, objects and one view layer update",
                documentation="README.md", blocks=[])
    if (repo/".git").exists():
        data["git_commit"] = capture("git", "-C", repo, "rev-parse", "HEAD")
        data["uncommitted"] = bool(capture("git", "-C", repo, "status", "--porcelain"))
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        folder = Path(tmp)
        binary = prepare_binary(repo, folder)
        fixture = folder / "sunward.glb"
        subprocess.run([binary / "joltcad", "export", scene, fixture], check=True)
        data["fixture_sha256"] = fingerprint(fixture)
        # Alternate order within successive pairs of blocks.
        for i, engine in enumerate(["joltcad", "blender", "blender", "joltcad", "joltcad", "blender"]):
            block = dict(engine=engine)
            if engine == "joltcad":
                ns = json.loads(capture(binary/"examples"/"sunward", scene, fixture, str(WARM + N)))
            else:
                report = folder / f"blender-{i}.json"
                subprocess.run([blender, "--background", "--factory-startup", "--python-exit-code", "1",
                                "-P", HERE / "blender_run.py", "--", fixture, report, str(WARM + N)],
                               check=True)
                result = json.loads(report.read_text())
                data["blender"] = result["version"]
                data["blender_revision"] = result["build"]
                ns = result["times"]
                block.update(validation=result["checked"], trial_phases=result["phases"][WARM:])
            block.update(warmups_ns=ns[:WARM], trials_ns=ns[WARM:])
            data["blocks"].append(block)
    medians = {}
    for engine in ("joltcad", "blender"):
        samples = [x for b in data["blocks"] if b["engine"]==engine for x in b["trials_ns"]]
        medians[engine] = statistics.median(samples) / 1_000_000
    data["median_ms"] = medians
    data["blender_time_divided_by_joltcad_time"] = medians["blender"] / medians["joltcad"]
    print(medians)
    with output.open("x") as f:
        f.write(json.dumps(data, indent=2)+"\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repo", type=Path, help="JoltCAD checkout")
    parser.add_argument("--blender", default="blender", help="Standalone Blender executable")
    parser.add_argument("--out", type=Path, default=Path("rerun.json"))
    args = parser.parse_args()
    if args.out.exists():
        parser.error("Choose an unused report path")
    main(args.repo.resolve(), args.blender, args.out.resolve())
