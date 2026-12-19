"""Check that at least one successful test executed every advertised verb.

Run from the checkout. Only this verification build enables the optional code
path. No commands, filenames or project data are emitted by that path.
"""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
from tempfile import TemporaryDirectory


# Freeze the original integrated command surface independently of the current
# help generator. Removing a verb from both the parser and help must still fail.
ORIGINAL = frozenset("""
accept array asset assets at bake beam bevel bind boolean bounds box build camera cameras catmull
character check clear clip clips cone copy cylinder decimate deform delete drift effects export
extrude frames fx fxcheck fxedit fxfocus glb_check help hologram inspect joinclip joint key keys kit
lathe leaf light lighting link links list lod loft loops maps mascot mat match materials mesh mirror
move offset origin pack packs paint paintmap panel particles pattern pbr pbrcheck pin play pose
project radial reduce region region_info require reshape rest rig rotate scale seamcheck shade shots
skin snap socket sockets source sphere start stats strain studio studio_check subdivide subsurface
sweep taper text torus trace track trial trim tube unbind undo unfx unkey unlink unpin unregion
unsnap unwrap uv uvflip uvkit viewpoint wave wear weights workspace
""".split())


def check_design_index(verbs, binary, env):
    docs = Path(__file__).resolve().parents[1] / "docs"
    index = (docs / "design-status.md").read_text(encoding="utf-8")
    counts = dict(A=12, M=12, C=12, S=10, T=11, O=9, R=10, P=11,
                  V=8, F=13, D=6, I=8, Q=7)
    missing = {f"{group}{n:02}" for group, total in counts.items()
               for n in range(1, total + 1)}
    for code, row in re.findall(r"^\| ([A-Z]\d\d) \| (.*)$", index, re.M):
        if code not in missing:
            raise SystemExit(f"Unknown or duplicate design item {code}")
        missing.remove(code)
        links = re.findall(r"\]\(([^)]+)\)", row)
        if (len(links) != 2 or not links[0].endswith(".md") or
                not links[1].startswith("../tests/") or
                not all((docs / link).is_file() for link in links)):
            raise SystemExit(f"{code} needs an existing guide and a test suite")
    unknown = set(re.findall(r"`([a-z_]+)`", index)) - verbs
    if unknown or missing:
        raise SystemExit(f"Unknown commands {sorted(unknown)}, missing items {sorted(missing)}")

    guide = (docs / "finishes.md").read_text(encoding="utf-8")
    examples = re.findall(r"^```text\n(.*?)\n```$", guide, re.S | re.M)
    if len(examples) < 2:
        raise SystemExit("Missing finish and layer examples")
    for example in examples:
        with TemporaryDirectory(prefix="design example ") as tmp:
            subprocess.run([binary, "run", "sample.forge", ";".join(example.splitlines())],
                           env=env, cwd=tmp, check=True, stdout=subprocess.DEVNULL)
    print(f"Checked {sum(counts.values())} design items and {len(examples)} finish examples")


def main():
    env = {**os.environ, "JOLTCAD_COMMAND_AUDIT": "1", "JOLTCAD_TIMINGS": "off",
           "JOLTCAD_NO_UPDATE": "1", "JOLTCAD_NO_DESKTOP": "1"}
    target = Path(env.get("CARGO_TARGET_DIR", "target")).resolve()
    binary = target / "release" / ("joltcad.exe" if os.name == "nt" else "joltcad")
    env["JOLTCAD_TEST_BIN"] = str(binary)
    seen = set()
    for cmd in [["cargo", "test", "--locked", "--release", "--features",
                 "command-audit", "--", "--nocapture"],
                [sys.executable, "tests/operation.py"]]:
        proc = subprocess.run(cmd, capture_output=True, env=env, text=True)
        if proc.returncode:
            sys.stderr.write(proc.stdout[-8000:] + proc.stderr[-8000:])
            raise SystemExit(proc.returncode)
        seen.update(re.findall(r"JOLT-COMMAND ([a-z0-9_]+)", proc.stderr))

    def read(*args):
        return json.loads(subprocess.check_output([binary, "capabilities", *args], env=env))

    expected = set()
    for group in read()["groups"]:
        offset = 0
        while offset is not None:
            page = read(group["id"], str(offset))
            for line in page["signatures"]:
                expected.update(line.split(" ", 1)[0].split("|"))
            offset = page["next"]
    if ORIGINAL - expected:
        raise SystemExit("Missing original commands: " + ", ".join(sorted(ORIGINAL - expected)))
    print(f"Executed {len(seen & expected)} of {len(expected)} advertised commands successfully")
    if expected - seen:
        raise SystemExit("Missing command smokes for " + ", ".join(sorted(expected - seen)))
    check_design_index(expected, binary, env)


if __name__ == "__main__":
    main()
