"""Linux release sweep in isolated processes with matched inputs, clock and seed."""
import json
import os
from pathlib import Path
import subprocess
import sys


def main(output):
    reports = []
    if not sys.platform.startswith("linux"):
        raise SystemExit("This measurement uses GNU time on Linux for per-child peak RSS.")
    lines = subprocess.check_output(
        ["cargo", "test", "--release", "--locked", "--test", "parallelism",
         "--no-run", "--message-format=json"], text=True)
    exe, = (obj["executable"] for obj in map(json.loads, lines.splitlines())
            if obj.get("executable") and obj["target"]["name"] == "parallelism")
    cores = len(os.sched_getaffinity(0))
    for count in dict.fromkeys((1, 3, cores, cores * 2)):
        proc = subprocess.run(
            ["/usr/bin/time", "-f", "RSS_KIB %M", exe, "--ignored", "--nocapture",
             "--exact", "throughput"],
            env={**os.environ, "RAYON_NUM_THREADS": str(count), "JOLTCAD_GPU": "off"},
            text=True, capture_output=True)
        if proc.returncode:
            raise SystemExit(proc.stderr + proc.stdout)
        row, = (json.loads(line[8:]) for line in proc.stdout.splitlines()
                if line.startswith("WORKERS "))
        row["peak_kib"], = (int(line.split()[1]) for line in proc.stderr.splitlines()
                            if line.startswith("RSS_KIB "))
        reports.append(row)
        print(row, flush=True)
    if len({r["hash"] for r in reports}) != 1:
        raise SystemExit("Worker counts produced different GLBs")
    with Path(output).open("x", encoding="utf-8") as f:
        json.dump({"logical_cpus": cores, "reports": reports}, f, indent=2)


if __name__ == "__main__":
    main(sys.argv[1])
