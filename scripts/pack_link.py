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


def link(args):
    with TemporaryDirectory(prefix="jolt-layout-") as tmp:
        folder = Path(tmp).resolve()
        probe = folder / "joltcad"
        first = [a for a in args if a not in ("-Wl,--strip-all", "-Wl,-s", "-s")]
        first[first.index("-o") + 1] = str(probe)
        subprocess.run(["cc", *first], check=True)
        env = dict(os.environ, JOLTCAD_GPU="off", JOLTCAD_TIMINGS="off",
                   JOLTCAD_NO_UPDATE="1", JOLTCAD_NO_DESKTOP="1", RAYON_NUM_THREADS="1")
        names = set()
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
            names.update(re.findall(r"^c?fn=\(\d+\) (_[RZ][a-zA-Z0-9_.$]+)$", report, re.M))
        if not names:
            raise SystemExit("No Rust symbols in Linux startup profile")
        order = folder / "startup.order"
        order.write_text("\n".join(sorted(names)) + "\n", encoding="ascii")
        subprocess.run(["cc", *args, "-Xlinker", f"--symbol-ordering-file={order}",
                        "-Wl,--no-warn-symbol-ordering"], check=True)


if __name__ == "__main__":
    link(sys.argv[1:])
