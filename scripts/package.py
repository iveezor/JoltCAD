"""Build a local Linux bundle from the Git index. No publication."""
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
from tempfile import TemporaryDirectory


ROOT = Path(__file__).resolve().parents[1]
PLATFORM = "x86_64-unknown-linux-gnu"
# The full asset directory is present in both complete and compact packages.
# Avoid embedding each image a second time in each executable.
DISTRIBUTION = ("--profile", "distribution", "--no-default-features",
                "--features", "gpu,reference,sculpt", "--bin", "joltcad")
INCLUDE = (".gitignore", "Cargo.toml", "Cargo.lock", "AGENTS.md", "API.md", "README.md", "PLAN.md",
           "SECURITY.md", "RELEASE.md", "THIRD_PARTY.txt", "joltcad", "codex-joltcad",
           "docs", "examples", "assets/mossbell", "src", "benchmarks", "samples", "scripts", "tests",
           ".github/workflows", ".gitattributes", "LICENSE*", "NOTICE*")
REQUIRED = (".gitignore", "LICENSE", "README.md", "API.md", "SECURITY.md", "RELEASE.md",
            "docs/BUILDING.md", "examples/racer.forge",
            "src/main.rs", "Cargo.toml", "Cargo.lock", "joltcad", "codex-joltcad",
            "THIRD_PARTY.txt", "benchmarks/island/README.md", "benchmarks/car/replay.py")


def command(*args, cwd=ROOT):
    return subprocess.check_output(args, cwd=cwd, text=True)


def snapshot(source, root=ROOT):
    """Build and ship exactly the same staged inputs, even in a used checkout."""
    files = []
    entries = command("git", "ls-files", "--stage", "-z", "--", *INCLUDE, cwd=root)
    for entry in entries.split("\0")[:-1]:
        header, name = entry.split("\t", 1)
        mode, _, stage = header.split()
        if name == "docs/media/play.gif":
            continue
        path = Path(name)
        if (mode not in ("100644", "100755") or stage != "0"
                or any(part.startswith(".") and part not in (".github", ".gitignore", ".gitattributes") for part in path.parts)
                or name.endswith((".forge.lock", ".pyc", ".blend1", "~", ".tmp", ".bak"))):
            raise SystemExit(f"Unexpected package input: {name}")
        files.append(name)
    for name in REQUIRED:
        if name not in files:
            raise SystemExit(f"Missing from Git index: {name}")
    subprocess.run(["git", "checkout-index", "--prefix", source.as_posix() + "/", "-z", "--stdin"],
                   cwd=root, input="\0".join(files) + "\0", text=True, check=True)
    local_paths = [os.fsencode(p) + b"/" for p in (Path.home(), root) if p != Path("/")]
    for name in files:
        path = source / name
        if not path.is_file() or path.resolve() != path:
            raise SystemExit(f"Expected a regular file: {name}")
        contents = path.read_bytes()
        if any(prefix in contents for prefix in local_paths):
            raise SystemExit(f"Local path in package input: {name}")
        if name.endswith(".md"):
            # The hosted film is a separate distribution, with its own permissions.
            doc = contents.decode()
            cleaned = re.sub(r"^<!-- film:start -->\n.*?^<!-- film:end -->\n?",
                             "", doc, flags=re.M | re.S)
            if any(x in cleaned for x in ("<!-- film:", "docs/media/play.gif",
                                           "/composer-cut", "/signal-cut")):
                raise SystemExit(f"Unresolved film link or marker: {name}")
            if cleaned != doc:
                path.write_bytes(cleaned.encode())
    return files


def package_info(info):
    # Do not leak login names, local permissions or host timestamps.
    info.uid = info.gid = info.mtime = 0
    info.uname = info.gname = ""
    info.mode = 0o755 if info.mode & 0o111 else 0o644
    return info


def glibc_requirement(binary):
    versions = re.findall(r"\bGLIBC_(\d+(?:\.\d+)+)", command("readelf", "-W", "-V", binary))
    if not versions:
        raise SystemExit("Unable to determine glibc requirement")
    return max(versions, key=lambda v: tuple(map(int, v.split("."))))


def build(source):
    subprocess.run([sys.executable, "scripts/assemble_api.py", "--check"], cwd=source, check=True)
    metadata = json.loads(command("cargo", "metadata", "--locked", "--filter-platform",
                                  PLATFORM, "--format-version=1", cwd=source))
    version = next(p["version"] for p in metadata["packages"] if p["name"] == "joltcad")
    if not (source / "API.md").read_text().startswith(f"# JoltCAD {version} "):
        raise SystemExit("Update the API heading to match Cargo.toml")
    notices = (source / "THIRD_PARTY.txt").read_text()
    for package in metadata["packages"]:
        name = package["name"]
        if name != "joltcad" and f"{name} {package['version']}     {package['license']}" not in notices:
            raise SystemExit(f"Update THIRD_PARTY.txt for {name}")

    # Remap the local checkout in panic diagnostics and prevent a user's
    # CARGO_BUILD_TARGET from silently producing an incompatible bundle.
    target = ROOT / "target/bundle"
    flags = [f"--remap-path-prefix={Path.home()}=/build", f"--remap-path-prefix={ROOT}=/build/JoltCAD"]
    # The optional native profile only orders the final executable's code.
    # Cross builds and ordinary Cargo builds use the default link driver.
    layout = os.environ.get("JOLTCAD_LAYOUT", "auto")
    native = sys.platform == "linux" and os.uname().machine == "x86_64"
    if layout not in ("auto", "on", "off"):
        raise SystemExit("Use JOLTCAD_LAYOUT=auto, on or off")
    profile = native and shutil.which("valgrind") and layout != "off"
    if layout == "on" and not profile:
        raise SystemExit("Native x86-64 Linux and Valgrind required for JOLTCAD_LAYOUT=on")
    order = []
    if profile:
        # Only the two launchers are executable in the source archive. Keep
        # this driver in the private build directory alongside the snapshot.
        driver = source.parent / "pack_link.py"
        shutil.copyfile(source / "scripts/pack_link.py", driver)
        driver.chmod(0o700)
        order = ["--", "-Clinker=" + str(driver.resolve())]
    subprocess.run(["cargo", "rustc" if profile else "build", "--locked", *DISTRIBUTION,
                    "--target", PLATFORM, "--target-dir", target, *order], cwd=source,
                   env={**os.environ, "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(flags)}, check=True)
    binary = target / PLATFORM / "distribution/joltcad"
    print(f"Required glibc symbol version: {glibc_requirement(binary)}", file=sys.stderr)
    return version, binary


def studio_plugin(scripts):
    # Byte-identical to Rust STUDIO_PLUGIN. Edit and Play share one trusted
    # motion library. Neither compiles code read from an imported scene.
    motion = (scripts / "StudioMotion.luau").read_bytes()
    return b"\n".join([motion, b"local joltMotionSource = [==[", motion, b"]==]",
                       (scripts / "StudioEffects.luau").read_bytes(),
                       (scripts / "StudioPreview.luau").read_bytes(),
                       (scripts / "StudioPlugin.luau").read_bytes()])


def archive(source, files, out, binary=None):
    stage = source.parent / out.name
    with stage.open("wb") as raw, gzip.GzipFile(filename="", fileobj=raw, mode="wb", mtime=0) as compressed, \
            tarfile.open(fileobj=compressed, mode="w|") as bundle:
        for name in files:
            bundle.add(source / name, arcname=f"JoltCAD/{name}", filter=package_info)
        if binary:
            plugin = source.parent / "JoltCAD.lua"
            plugin.write_bytes(studio_plugin(source / "scripts"))
            bundle.add(plugin, arcname="JoltCAD/JoltCAD.lua", filter=package_info)
            bundle.add(binary, arcname="JoltCAD/target/release/joltcad", filter=package_info)
    checksum = stage.with_name(stage.name + ".sha256")
    with stage.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    checksum.write_text(f"{digest}  {out.name}\n")
    stage.replace(out)
    checksum.replace(out.with_name(checksum.name))


def main():
    if f"host: {PLATFORM}" not in command("rustc", "-vV"):
        raise SystemExit(f"Build the release archive on {PLATFORM}")
    dest = ROOT / "dist"
    dest.mkdir(exist_ok=True)
    with TemporaryDirectory(dir=dest) as tmp:
        source = Path(tmp) / "source"
        files = snapshot(source)
        version, binary = build(source)
        out = dest / f"JoltCAD-{version}-linux-x86_64.tar.gz"
        archive(source, files, dest / f"JoltCAD-{version}-source.tar.gz")
        archive(source, files, out, binary)
    print(out)


if __name__ == "__main__":
    main()
