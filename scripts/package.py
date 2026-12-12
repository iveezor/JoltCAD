"""Build a local Linux bundle from a Git checkout. No upload or publication."""
import json
import os
from pathlib import Path
import subprocess
import tarfile
from tempfile import TemporaryDirectory


ROOT = Path(__file__).resolve().parents[1]
PLATFORM = "x86_64-unknown-linux-gnu"
INCLUDE = ("Cargo.toml", "Cargo.lock", "AGENTS.md", "API.md", "README.md", "PLAN.md",
           "THIRD_PARTY.txt", "joltcad", "codex-joltcad", "docs", "examples", "src",
           "samples", "scripts", "tests", ".github/workflows", "LICENSE*", "NOTICE*")


def command(*args):
    return subprocess.check_output(args, cwd=ROOT, text=True)


def package_info(info):
    # Archive headers should never contain the builder's login or group.
    info.uid = info.gid = 0
    info.uname = info.gname = ""
    return info


def main():
    if f"host: {PLATFORM}" not in command("rustc", "-vV"):
        raise SystemExit(f"Build the release archive on {PLATFORM}")
    files = command("git", "ls-files", "-z", "--", *INCLUDE).split("\0")[:-1]
    for required in ("README.md", "docs/BUILDING.md", "examples/racer.forge",
                     "src/main.rs", "Cargo.lock", "joltcad"):
        if required not in files:
            raise SystemExit(f"Missing from Git index: {required}")
    for name in files:
        path = ROOT / name
        if (not path.is_file() or path.resolve() != path
                or name.endswith((".forge.lock", ".pyc", ".blend1", "~"))):
            raise SystemExit(f"Unexpected package input: {name}")

    metadata = json.loads(command("cargo", "metadata", "--locked", "--filter-platform",
                                  PLATFORM, "--format-version=1"))
    version = next(p["version"] for p in metadata["packages"] if p["name"] == "joltcad")
    notices = (ROOT / "THIRD_PARTY.txt").read_text()
    for package in metadata["packages"]:
        name = package["name"]
        if name != "joltcad" and f"{name} {package['version']}     {package['license']}" not in notices:
            raise SystemExit(f"Update THIRD_PARTY.txt for {name}")

    # Rust embeds source paths in panic diagnostics. Use build paths in the release.
    target = ROOT / "target/bundle"
    flags = [f"--remap-path-prefix={Path.home()}=/build"]
    if not ROOT.is_relative_to(Path.home()):
        flags.append(f"--remap-path-prefix={ROOT}=/build/JoltCAD")
    subprocess.run(["cargo", "build", "--locked", "--release", "--target-dir", target],
                   cwd=ROOT, env={**os.environ, "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(flags)},
                   check=True)
    binary = target / "release/joltcad"
    out = ROOT / "dist" / f"JoltCAD-{version}-linux-x86_64.tar.gz"
    out.parent.mkdir(exist_ok=True)
    with TemporaryDirectory(dir=out.parent) as tmp:
        stage = Path(tmp) / out.name
        with tarfile.open(stage, "w:gz") as bundle:
            for name in files:
                bundle.add(ROOT / name, arcname=f"JoltCAD/{name}", filter=package_info)
            bundle.add(binary, arcname="JoltCAD/target/release/joltcad", filter=package_info)
            bundle.add(ROOT / "examples/racer.forge", arcname="JoltCAD/studio.forge",
                       filter=package_info)
        stage.replace(out)
    print(out)


if __name__ == "__main__":
    main()
