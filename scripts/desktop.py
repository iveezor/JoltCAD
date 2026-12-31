"""Build a native desktop archive from the Git index and test the extracted files."""
import hashlib
import json
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import sys
import tempfile
import zipfile

from package import DISTRIBUTION, ROOT, command, snapshot, studio_plugin

HOSTS = {
    "x86_64-pc-windows-msvc": "windows-x86_64",
    "aarch64-apple-darwin": "macos-arm64",
    "x86_64-apple-darwin": "macos-x86_64",
}


def run(*args, cwd=ROOT, **kwargs):
    subprocess.run(args, check=True, cwd=cwd, **kwargs)


def windows(folder, build, cargo, source, version):
    shutil.copy2(build / "joltcad.exe", folder / "joltcad-cli.exe")
    sdk = Path(os.environ["ProgramFiles(x86)"]) / "Windows Kits/10/bin"
    candidates = [
        p for p in sdk.glob("10.*/x64/rc.exe")
        if all(part.isdigit() for part in p.parents[1].name.split("."))
    ]
    if not candidates:
        raise SystemExit(f"Windows SDK rc.exe not found under {sdk}")
    rc = max(candidates, key=lambda p: tuple(map(int, p.parents[1].name.split("."))))
    core_version = version.split("-", 1)[0].split("+", 1)[0]
    numeric = ",".join((core_version.split(".") + ["0", "0", "0", "0"])[:4])
    script = source / "app.rc"
    script.write_text(f'1 ICON "docs/icons/JoltCAD.ico"\n1 VERSIONINFO\n'
                      f'FILEVERSION {numeric}\n'
                      f'PRODUCTVERSION {numeric}\n'
                      'FILETYPE 1\nBEGIN\n BLOCK "StringFileInfo"\n BEGIN\n'
                      '  BLOCK "040904B0"\n  BEGIN\n'
                      '   VALUE "FileDescription", "JoltCAD"\n'
                      f'   VALUE "FileVersion", "{version}"\n'
                      '   VALUE "ProductName", "JoltCAD"\n'
                      '  END\n END\n BLOCK "VarFileInfo"\n BEGIN\n'
                      '  VALUE "Translation", 0x409, 1200\n END\nEND\n')
    run(rc, "/nologo", "app.rc", cwd=source)
    cargo("rustc", "--features", "desktop", "--",
          "-C", f"link-arg={source / 'app.res'}")
    shutil.copy2(build / "joltcad.exe", folder / "JoltCAD.exe")
    return "JoltCAD.exe", "joltcad-cli.exe"


def macos(folder, build, source, version):
    app = folder / "JoltCAD.app"
    contents = app / "Contents"
    exe = contents / "MacOS/joltcad"
    exe.parent.mkdir(parents=True)
    shutil.copy2(build / "joltcad", exe)
    icons = source / "JoltCAD.iconset"
    icons.mkdir()
    resources = contents / "Resources"
    resources.mkdir()
    for size in (16, 32, 128, 256, 512):
        for scale in (1, 2):
            edge = str(size * scale)
            dest = icons / f'icon_{size}x{size}{"@2x" if scale == 2 else ""}.png'
            run("sips", "-z", edge, edge, source / "docs/icons/JoltCAD.png",
                "--out", dest, stdout=subprocess.DEVNULL)
    run("iconutil", "-c", "icns", icons, "-o", resources / "JoltCAD.icns")
    info = dict(CFBundleName="JoltCAD", CFBundleDisplayName="JoltCAD", CFBundleExecutable="joltcad",
                CFBundleIdentifier="com.iveezor.joltcad", CFBundleIconFile="JoltCAD.icns",
                CFBundleVersion=version, CFBundleShortVersionString=version, CFBundlePackageType="APPL",
                NSHighResolutionCapable=True, LSMinimumSystemVersion="13.0")
    (contents / "Info.plist").write_bytes(plistlib.dumps(info))
    run("codesign", "--force", "--sign", "-", "--timestamp=none", app)
    launcher = folder / "joltcad"
    launcher.write_text('#!/bin/sh\nset -eu\nbase=$(CDPATH="" cd -- "$(dirname -- "$0")" && pwd -P)\n'
                        'exec "$base/JoltCAD.app/Contents/MacOS/joltcad" "$@"\n')
    launcher.chmod(0o755)
    return "JoltCAD.app", "joltcad"


def package(tmp, host):
    source = tmp / "input"
    files = snapshot(source)
    metadata = json.loads(command("cargo", "metadata", "--locked", "--filter-platform", host,
                                  "--format-version=1", cwd=source))
    version = next(p["version"] for p in metadata["packages"] if p["name"] == "joltcad")
    notices = (source / "THIRD_PARTY.txt").read_text(encoding="utf-8")
    for dep in metadata["packages"]:
        mark = f"{dep['name']} {dep['version']}     {dep['license']}"
        if dep["name"] != "joltcad" and mark not in notices:
            raise SystemExit(f"Missing dependency notice for {mark}")
    if not (source / "API.md").read_bytes().startswith(f"# JoltCAD {version} ".encode()):
        raise SystemExit("API version mismatch")
    target = ROOT / "target/desktop"
    flags = [f"--remap-path-prefix={Path.home()}=/build", f"--remap-path-prefix={ROOT}=/build/JoltCAD"]
    if sys.platform == "win32":
        flags += ["-C", "target-feature=+crt-static"]
    env = {**os.environ, "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(flags), "MACOSX_DEPLOYMENT_TARGET": "13.0"}

    # Cargo.toml already sets opt-level="z" for cross-platform GPU crates;
    # keep Windows-only binding overrides here so non-Windows builds stay warning-free.
    compact_gpu = []
    if os.name == "nt":
        for dep in ("windows", "windows-core"):
            compact_gpu.extend(("--config", f'profile.distribution.package.{dep}.opt-level="z"'))

    def cargo(action, *args):
        profile = ("--release",) if action == "test" else DISTRIBUTION
        run("cargo", *compact_gpu, action, *profile, "--locked", "--target-dir", target, "--target", host,
            *args, cwd=source, env=env)

    cargo("test", "--no-fail-fast")
    cargo("build")
    folder = tmp / "JoltCAD"
    folder.mkdir()
    for name in files:
        if name.startswith((".github/", ".git")) or (os.name == "nt" and name in ("joltcad", "codex-joltcad")):
            continue
        dst = folder / name
        dst.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source / name, dst)
    (folder / "JoltCAD.lua").write_bytes(studio_plugin(source / "scripts"))
    build = target / host / "distribution"
    if os.name == "nt":
        app, cli = windows(folder, build, cargo, source, version)
    else:
        app, cli = macos(folder, build, source, version)
    (folder / "START HERE.txt").write_text(
        f"JoltCAD {version}\n\n1. Extract the whole ZIP to a permanent folder. Open {app}.\n"
        "2. Every launch creates a blank file in JoltCAD/Projects in your home folder. Use File to open a project or demo.\n"
        f"3. In your AI client, add an MCP stdio server with the absolute path to {cli} and one argument, mcp.\n"
        f"   Run {cli} workspace from this folder to print the active scene path.\n"
        "4. Ask your client to inspect the scene before editing. See README.md and docs/ai-clients.md.\n"
        "Read LICENSE and THIRD_PARTY.txt. This build has no verified publisher signature.\n")
    out = tmp / f"JoltCAD-{version}-{HOSTS[host]}.zip"
    with zipfile.ZipFile(out, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for p in sorted(folder.rglob("*")):
            if p.is_file():
                info = zipfile.ZipInfo(p.relative_to(tmp).as_posix(), date_time=(1980, 1, 1, 0, 0, 0))
                info.create_system = 3
                info.compress_type = zipfile.ZIP_DEFLATED
                mode = 0o755 if (os.name != "nt" and p.stat().st_mode & 0o111) else 0o644
                info.external_attr = (0o100000 | mode) << 16
                z.writestr(info, p.read_bytes(), compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)
    extracted = tmp / "Test installation"
    extracted.mkdir()
    if os.name == "nt":
        with zipfile.ZipFile(out) as z:
            z.extractall(extracted)
    else:
        run("ditto", "-x", "-k", out, extracted)
        run("codesign", "--verify", "--strict", "--deep", extracted / "JoltCAD" / app)
    run(sys.executable, ROOT / "tests/desktop.py", extracted / "JoltCAD", version, cwd=extracted)
    final = ROOT / "dist" / out.name
    out.replace(final)
    final.with_suffix(".zip.sha256").write_bytes(
        f"{hashlib.sha256(final.read_bytes()).hexdigest()}  {final.name}\n".encode())
    print(final)


if __name__ == "__main__":
    native = next(x.split(": ")[1] for x in command("rustc", "-vV").splitlines() if x.startswith("host: "))
    if native not in HOSTS or (sys.argv[1:] and sys.argv[1:] != [HOSTS[native]]):
        raise SystemExit(f"Expected a matching native Windows or Mac host, got {native}")
    dest = ROOT / "dist"
    dest.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=dest) as tmp:
        package(Path(tmp).resolve(), native)
