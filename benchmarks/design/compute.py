"""Profile CPU and GPU work on copies of the three comparison fixtures."""
import argparse
import json
import os
from pathlib import Path
import subprocess

CASES = {
    "sword": ("sword/joltcad/source.forge", ".21 -1.35 .53 0 0 .46 52", ""),
    "car": ("car/joltcad/source.forge", "5 -6 3.4 0 0 .8 46", ""),
    "dragon": ("dragon/joltcad/source.forge", "9 -17 6 0 0 .5 44", "Hover .375"),
}


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("binary", type=Path)
    args.add_argument("fixtures", type=Path)
    args.add_argument("output", type=Path)
    args.add_argument("--backend", default="gpu", choices=["cpu", "auto", "gpu"])
    args.add_argument("--runs", type=int, default=21)
    opts = args.parse_args()
    opts.output.mkdir(parents=True, exist_ok=False)
    env = dict(os.environ, JOLTCAD_NO_UPDATE="1", JOLTCAD_NO_DESKTOP="1")
    failures = []
    for key, (rel, view, motion) in CASES.items():
        source = opts.fixtures / rel
        path = opts.output / (key + ".forge")
        path.write_bytes(source.read_bytes() + f"\ncamera Profile {view} 36 768 512\n".encode())
        cmd = f"gpucheck Profile {motion} backend={opts.backend} runs={opts.runs}"
        output = subprocess.check_output([opts.binary, "run", path, cmd], text=True, env=env)
        data = json.JSONDecoder().raw_decode(output[output.index("{"):])[0]
        (opts.output / (key + ".json")).write_text(json.dumps(data, indent=2) + "\n")
        print(key, data["backend"], data["native_skin_peak_mm"])
        for name, status in data["passes"].items():
            duration = status["cpu_us"]["median"]
            if status.get("gpu_us"):
                gpu = status["gpu_us"]["median"] + status["upload_us"] + status["readback_us"]
                print(name, "cpu", round(duration), "gpu with transfers", round(gpu),
                      status["choice"], "max error", status["max_error"])
                if not status["within_tolerance"]:
                    failures.append((key, name, status["max_error"]))
    if failures:
        raise SystemExit(f"CPU retained for out-of-tolerance passes: {failures}")


if __name__ == "__main__":
    main()
