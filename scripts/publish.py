"""Publish only the four matching, tested CI artifacts for a main push."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
REPO = "iveezor/JoltCAD"
RECORD = "JoltCAD-update-v1"
PLATFORMS = {
    "linux-x86_64": ("target/release/joltcad",),
    "windows-x86_64": ("joltcad-cli.exe", "JoltCAD.exe"),
    "macos-arm64": ("JoltCAD.app/Contents/MacOS/joltcad",),
    "macos-x86_64": ("JoltCAD.app/Contents/MacOS/joltcad",),
}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def inspect(archive, programs):
    with (zipfile.ZipFile(archive) if archive.suffix == ".zip" else tarfile.open(archive)) as handle:
        def read(name):
            name = "JoltCAD/" + name
            return handle.read(name) if isinstance(handle, zipfile.ZipFile) else handle.extractfile(name).read()
        for doc in ("LICENSE", "API.md", "Cargo.lock", "THIRD_PARTY.txt", "scripts/update-public.pem"):
            require(read(doc) == (ROOT / doc).read_bytes(), f"Mismatched {doc} in {archive.name}")
        return {exe: digest(read(exe)) for exe in programs}


def collect(folder, version, build, tag):
    targets = {}
    sums = []
    uploads = []
    for target, programs in [*PLATFORMS.items(), ("source", ())]:
        suffix = ".tar.gz" if target in ("linux-x86_64", "source") else ".zip"
        name = f"JoltCAD-{version}-{target}{suffix}"
        archive = folder / name
        sha = digest(archive.read_bytes())
        expected = f"{sha}  {name}"
        sidecar = folder / (name + ".sha256")
        require(sidecar.read_text().strip() == expected, "Checksum mismatch in " + name)
        sums.append(expected)
        uploads.extend([archive, sidecar])
        files = inspect(archive, programs)
        if programs:
            require(archive.stat().st_size < 128 * 1024 * 1024, "Update exceeds client size limit")
            targets[target] = {"name": name, "sha256": sha, "files": files}
    checksums = folder / "SHA256SUMS.txt"
    checksums.write_text("\n".join(sums) + "\n")
    uploads.append(checksums)
    data = {"format": "joltcad-update-v1", "tag": tag, "build": build, "targets": targets}
    return json.dumps(data, sort_keys=True, separators=(",", ":")).encode(), uploads


def sign(payload, key, public_key):
    # Keep the private key off disk and out of command lines.
    with tempfile.TemporaryDirectory() as tmp:
        message = Path(tmp) / "message"
        signature = Path(tmp) / "signature"
        message.write_bytes(payload)
        subprocess.run(["openssl", "pkeyutl", "-sign", "-rawin", "-inkey", "/dev/stdin",
                        "-in", message, "-out", signature], input=key, check=True)
        subprocess.run(["openssl", "pkeyutl", "-verify", "-rawin", "-pubin", "-inkey", public_key,
                        "-sigfile", signature, "-in", message], check=True)
        return signature.read_bytes() + payload


def gh(*args):
    return subprocess.check_output(["gh", *args], text=True).strip()


def api(resource):
    return json.loads(gh("api", f"repos/{REPO}/{resource}"))


def publish():
    key = os.environ.pop("JOLTCAD_UPDATE_SIGNING_KEY").encode()
    require(os.environ["GITHUB_REPOSITORY"] == REPO and os.environ["GITHUB_REF"] == "refs/heads/main"
            and os.environ["GITHUB_EVENT_NAME"] == "push", "Only main pushes may publish")
    sha = os.environ["GITHUB_SHA"]
    build = int(os.environ["GITHUB_RUN_NUMBER"])
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]
    folder = ROOT / "dist"
    latest = api("releases/latest")
    if latest["target_commitish"] == sha:
        print("This commit already has a release.")
        return
    tag = f"v{version}"
    if api(f"git/matching-refs/tags/{tag}"):
        tag += f"-build.{build}"
    payload, uploads = collect(folder, version, build, tag)
    record = folder / RECORD
    record.write_bytes(sign(payload, key, ROOT / "scripts/update-public.pem"))
    uploads.append(record)
    base = f"https://github.com/{REPO}"
    notes = folder / "notes.md"
    notes.write_text(f"""**JoltCAD {version} · Build {build}**

This release takes a model from idea to game asset inside any triangle limit. Existing scenes open without migration.

- **Triangle limits that hold:** `budget * 5000` brings a whole model to at most that many triangles, with small parts moved into textures and spokes, chains and fur as cards ([guide]({base}/blob/{tag}/docs/optimize.md#a-whole-model-inside-a-limit)).
- **Animals and people:** `body` builds 46 kinds with coats and clothes, `autorig` and `moves` animate them ([guide]({base}/blob/{tag}/docs/assets.md#animals-and-people)).
- **Nature, houses and maps:** trees, cliffs, terrain, ponds and houses to walk into, planted along roads ([guide]({base}/blob/{tag}/docs/assets.md#nature)).
- **Machine parts and surfaces:** `detail`, `gear`, `coat`, `shader`, `print`, `fur` and `hair` ([parts]({base}/blob/{tag}/docs/details.md), [surfaces]({base}/blob/{tag}/docs/assets.md#finished-surfaces)).
- **Import and ship:** read GLB, FBX and OBJ, rebuild them light, and write files for Unity, Unreal, Godot, Roblox and the web ([guide]({base}/blob/{tag}/docs/assets.md#ship-to-an-engine)).
- **Scripts:** loops, formulas and your own commands in a batch ([guide]({base}/blob/{tag}/docs/script.md)).
- **Faster pictures and films** on Macs and on graphics cards without ray tracing units, and no more empty pictures when a Mac's graphics driver stops a long render.

At 300 to 500 triangles a complicated machine can lose a thin part. The Roblox map export has not been checked in Roblox Studio itself yet.

The full engine has **476 commands across 33 groups** and four optional offline CLI workers (`designflow`, `precision`, `interchange`, `evaluation`):

- **Modeling, organics & assemblies:** Editable polygon cages with selective `fillet` and live `cutlive` booleans, 3D NURBS/Bézier curves and ornament generators, SDF `fleshblend`, non-destructive `sculpt` layers, quad-flow retopology, `groom` hair/fur, and physical-unit Class-A `bodypatch` panels with `panelgap` and `sweepjoint` checks.
- **Materials, rigging, FX & delivery:** Physical `tilemap`/`stripmap`, 10-channel `multibake`, signed `cavity`, 3D painting, Khronos-extended optical `finish` and `layer` stacks, IK/spline-IK/secondary/wheel/retarget rigging with `strainsweep` and `loopcheck`, locked `lookdev`/`examine` inspection, progressive CPU HDR `reference` path tracing, `motionlod`, and `deliver` profiles (`edit`, `playback`, `joint`, `gpu`).
- **Examples & guides:** Open the [workshop]({base}/blob/{tag}/examples/workshop.forge) for fitted lettering, swept geometry, folded leaves and worn steel, or explore [Mossbell Station]({base}/blob/{tag}/examples/mossbell.forge) at eye level ([linked rooms]({base}/blob/{tag}/docs/mapcraft.md), [bellhop mascot]({base}/blob/{tag}/docs/mascot.md), [painted seams and trim]({base}/blob/{tag}/docs/paintcraft.md), [surface maps]({base}/blob/{tag}/docs/pbr.md)). Query `joltcad capabilities` or `help craft` from your AI client, and see the [release notes]({base}/blob/{tag}/RELEASE.md) for compatibility and details.

On 0.7.0 or later, check for updates in **File**. Reopen JoltCAD and restart the MCP server in your AI client to use the new commands. Linux downloads target Ubuntu 24.04 with glibc 2.39.

**Upgrading from 0.6.1 or earlier?** Download once and extract into a new folder. Keep your existing project and linked PNGs. The new viewer downloads signed updates in the background. Restart the viewer and your AI server to use them.

| Desktop | Download |
|---|---|
| Windows x64 | [ZIP]({base}/releases/download/{tag}/JoltCAD-{version}-windows-x86_64.zip) |
| Mac · Apple silicon | [ZIP]({base}/releases/download/{tag}/JoltCAD-{version}-macos-arm64.zip) |
| Mac · Intel | [ZIP]({base}/releases/download/{tag}/JoltCAD-{version}-macos-x86_64.zip) |
| Linux x86-64 | [tar.gz]({base}/releases/download/{tag}/JoltCAD-{version}-linux-x86_64.tar.gz) |

[Setup]({base}/blob/{tag}/docs/BUILDING.md) · [API Reference]({base}/blob/{tag}/API.md) · [Release notes]({base}/blob/{tag}/RELEASE.md) · [Changes]({base}/compare/{latest["tag_name"]}...{tag}) · [License]({base}/blob/{tag}/LICENSE)

The update signature authenticates JoltCAD packages. Windows has no publisher certificate and Mac builds are ad hoc signed without notarization. System policy may block a first launch. Free for personal and commercial use under the included proprietary license.
""")
    if api("commits/main")["sha"] != sha:
        print("A newer push reached main. Leaving the live channel unchanged.")
        return
    gh("release", "create", tag, "--target", sha, "--draft", "--title", f"JoltCAD {version} · Build {build}",
       "--notes-file", notes, *uploads)
    release = next(r for r in api("releases?per_page=100") if r["tag_name"] == tag)
    require(release["draft"] and release["target_commitish"] == sha, "Unexpected release")
    require({a["name"]: a["digest"] for a in release["assets"]} ==
            {p.name: "sha256:" + digest(p.read_bytes()) for p in uploads}, "GitHub asset mismatch")
    require(api("commits/main")["sha"] == sha, "A newer push superseded this draft")
    gh("release", "edit", tag, "--draft=false", "--latest")
    require(api("releases/latest")["tag_name"] == tag, "Latest release mismatch")
    print(f"Published {base}/releases/tag/{tag}")


if __name__ == "__main__":
    publish()
