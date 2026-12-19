#!/usr/bin/env python3
"""Group frequently used CLI code into fewer executable pages on Linux.

A Rust linker driver for the final x86-64 distribution binary only. Link
once with symbols, collect names from a disposable local document, then
link the same objects with LLD's order hint and the original strip flags.
No project inputs or profiling dependencies enter the installed runtime.
"""
import os
from pathlib import Path
import re
import subprocess
import sys
from tempfile import TemporaryDirectory


RUST_SYMBOL = re.compile(r"^_[RZ][a-zA-Z0-9_.$]+$")


def uses_lld(args):
    linker_flags = []
    i = 0
    while i < len(args):
        arg = args[i]
        if arg == "-B" and i + 1 < len(args):
            linker_flags.extend((arg, args[i + 1]))
            i += 2
        elif arg.startswith(("-fuse-ld=", "-B", "--ld-path=")):
            linker_flags.append(arg)
            i += 1
        else:
            i += 1
    try:
        proc = subprocess.run(
            ["cc", *linker_flags, "-Wl,--version"],
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            check=False,
        )
    except OSError:
        return False
    return bool(re.search(r"(?m)\bLLD\b", proc.stdout))


def collect_weights(report, weights):
    sym_table = {}
    current = None
    in_call = False
    pos_count = 1
    for line in report.splitlines():
        if line.startswith("positions:"):
            pos_count = max(1, len(line.split()) - 1)
        elif line.startswith(("fn=", "cfn=")):
            is_call = line.startswith("cfn=")
            rest = line[4:] if is_call else line[3:]
            match = re.match(r"^\((\d+)\)(?:\s+(.+))?$", rest)
            if match:
                idx, name = match.group(1), match.group(2)
                if name:
                    sym_table[idx] = name
                else:
                    name = sym_table.get(idx)
            else:
                name = rest.strip()
            if name and not RUST_SYMBOL.match(name):
                name = None
            if is_call:
                in_call = False
            else:
                current = name
                in_call = False
            if name is not None:
                weights.setdefault(name, 0)
        elif line.startswith("calls="):
            in_call = True
        elif line and (line[0].isdigit() or line[0] in "+-*"):
            parts = line.split()
            if len(parts) > pos_count and parts[pos_count].isdigit():
                ir = int(parts[pos_count])
                if in_call:
                    in_call = False
                elif current is not None:
                    weights[current] = weights.get(current, 0) + ir


def link(args):
    if not uses_lld(args):
        if os.environ.get("JOLTCAD_LAYOUT") == "on":
            raise SystemExit("LLD required for JOLTCAD_LAYOUT=on")
        subprocess.run(["cc", *args], check=True)
        return
    with TemporaryDirectory(prefix="jolt-layout-") as tmp:
        folder = Path(tmp).resolve()
        probe = folder / "joltcad"
        first = [a for a in args if a not in ("-Wl,--strip-all", "-Wl,-s", "-s")]
        first[first.index("-o") + 1] = str(probe)
        subprocess.run(["cc", *first], check=True)
        env = dict(os.environ, JOLTCAD_GPU="off", JOLTCAD_TIMINGS="off",
                   JOLTCAD_NO_UPDATE="1", JOLTCAD_NO_DESKTOP="1", RAYON_NUM_THREADS="1")
        weights = {}
        for command in (
            "mat paint 225588 .15 .37;box hull 2 2 .5 .04 3 :paint;"
            "cylinder post .15 1 16;camera main 3 -4 1 0 0 0 50 36 96 64;require",
            "move post 0 0 .5;bounds;check",
            "export proof.glb",
        ):
            subprocess.run(
                ["valgrind", "--quiet", "--tool=callgrind", "--demangle=no",
                 "--callgrind-out-file=profile", probe, "run", "probe.forge", command],
                cwd=folder, env=env, stdout=subprocess.DEVNULL, check=True, timeout=60)
            report = (folder / "profile").read_text(errors="replace")
            collect_weights(report, weights)
        if not weights:
            raise SystemExit("No Rust symbols in Linux startup profile")
        ordered = sorted(weights, key=lambda name: (-weights[name], name))
        order = folder / "startup.order"
        order.write_text("\n".join(ordered) + "\n", encoding="ascii")
        subprocess.run(["cc", *args, "-Xlinker", f"--symbol-ordering-file={order}",
                        "-Wl,--no-warn-symbol-ordering"], check=True)


if __name__ == "__main__":
    link(sys.argv[1:])
