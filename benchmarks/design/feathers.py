"""Reproduce the two detail levels from tests/paths.rs under matched cameras."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess

from PIL import Image


CAMERAS = (
    "camera lit 0 -1.11 .104 0 0 .104 100 36 640 512",
    "camera profile .57 -.255 .151 0 0 .104 61 36 640 512",
    "camera grazing .206 -.189 .222 .073 -.013 .146 64 36 640 512",
)
LOWER = "pathset right steps=8 quality=delivery;pathset left steps=8 quality=delivery"
CLAY = ";".join(f"mat {name} CCCBC7 0 .64" for name in ("gold", "shadow", "satin"))


def envelope(path):
    """Use the same warm-pixel contour as the Rust test at twice its resolution."""
    with Image.open(path) as frame:
        if frame.size != (640, 512) or frame.mode != "RGB":
            raise ValueError("expected a 640 by 512 RGB frame")
        rgb = frame.load()
        mask = {(x, y) for y in range(frame.height) for x in range(frame.width)
                if rgb[x, y][0] > rgb[x, y][2] + 3}
    peaks = []
    for start in (0, 320):
        high = low = count = 0
        rising = True
        for x in range(start, start+320):
            height = next((512-y for y in range(512) if (x, y) in mask), 0)
            if rising:
                high = max(high, height)
                if high >= height+4:
                    count += 1
                    low, rising = height, False
            else:
                low = min(low, height)
                if height >= low+4:
                    high, rising = height, True
        peaks.append(count)
    if peaks != [6, 6]:
        raise ValueError(f"expected six visible tips per wing, found {peaks}")
    return mask, peaks


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("engine", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    dest = args.output.resolve()
    dest.mkdir(parents=True, exist_ok=False)
    env = dict(os.environ, JOLTCAD_GPU="off", JOLTCAD_NO_UPDATE="1", JOLTCAD_NO_DESKTOP="1")

    def run(*cmd):
        return subprocess.check_output([args.engine.resolve(), *cmd], env=env, text=True)

    base = Path(__file__).with_suffix(".jolt").read_text(encoding="utf-8").strip()
    metrics, masks = {}, {}
    for name, extra in (("master", []), ("reduced", [LOWER])):
        art = dest/"art"/"wings"/name
        art.mkdir(parents=True)
        model = dest/f"{name}.forge"
        recipe = ";".join([base, *extra, *CAMERAS, "require"])
        run("run", model, recipe)
        checks = run("run", model, "stats;intersections right;intersections left;pathinfo right;pathinfo left")
        if any(checks.count(tag) != 2 for tag in ("intersections=0 []", "feathers=6 ", "marks=36 ")):
            raise ValueError(checks)
        n = int(re.search(r"(\d+) tris", checks)[1])
        run("export", model, dest/f"{name}.glb")
        for view in ("profile", "lit", "grazing"):
            run("render", model, art/f"{view}.png", view)
        clay = dest/f"{name}-clay.forge"
        run("run", clay, recipe+";"+CLAY+";require")
        run("render", clay, art/"clay.png", "lit")
        masks[name], tips = envelope(art/"lit.png")
        metrics[name] = dict(triangles=n, tips=tips, self_intersections_per_wing=[0, 0],
                             marks_per_wing=[36, 36])
    m, r = masks["master"], masks["reduced"]
    metrics["front_mask_iou"] = len(m & r)/len(m | r)
    metrics["triangle_savings"] = 1-metrics["reduced"]["triangles"]/metrics["master"]["triangles"]
    if metrics["front_mask_iou"] <= .98 or metrics["triangle_savings"] < .25:
        raise ValueError(f"detail regression: {metrics}")
    study = dict(schema="joltcad.detail.v1", route="native", size=[640, 512], briefs=[
        dict(id="wings", category="ornament", split="development", motion=False,
             reference="Two gold wings with six tapered feathers on each side, raised bright crests and fine chased marks.")
    ])
    for name, data in (("metrics", metrics), ("study", study)):
        (dest/f"{name}.json").write_text(json.dumps(data, indent=2)+"\n", encoding="utf-8")
    print(json.dumps(metrics))


if __name__ == "__main__":
    main()
