"""Launch an isolated X server for the interactive viewport smoke test."""
import os
from pathlib import Path
import subprocess
import tempfile
import time
import sys

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "target/release/joltcad"


def command(*args):
    return subprocess.check_output(args, timeout=10)


def wait_for(condition, message):
    deadline = time.monotonic() + 12
    while time.monotonic() < deadline:
        value = condition()
        if value:
            return value
        time.sleep(.10)
    raise AssertionError(message)


def check(scene):
    command(BIN, "run", scene, "mat body E74717;box car 3 1 1 .08 :body;require")
    with tempfile.TemporaryFile() as log, subprocess.Popen(
        [BIN, "view", scene], stderr=log
    ) as viewer:
        try:
            window = command("xdotool", "search", "--sync", "--onlyvisible",
                             "--pid", str(viewer.pid), "--name", "^JoltCAD$").splitlines()[0]

            def capture():
                return command("xwd", "-silent", "-id", window)

            def colored(red):
                # Ignore the header and look for a large area of saturated paint.
                pixels = capture()[-(1120 * 800 * 4):]
                b, g, r = (pixels[i::256] for i in range(3))
                count = sum(1 for x, y, z in zip(r, g, b)
                            if (x if red else z) > 2 * max(y, z if red else x))
                return pixels if count > 100 else None

            wait_for(lambda: colored(True), "initial orange scene did not render")
            command(BIN, "run", scene, "mat body 103AF0")
            wait_for(lambda: colored(False), "live edit did not change the viewport")
            valid = scene.read_bytes()
            time.sleep(.4)
            last = capture()
            scene.write_bytes(b"invalid_op name\n")
            wait_for(lambda: log.tell() > 0, "invalid scene was not reported")
            time.sleep(.4)
            assert capture() == last, "invalid edit replaced the displayed scene"
            scene.write_bytes(valid + b"mat body E74717\n")
            wait_for(lambda: colored(True), "viewport did not recover")
            command("xdotool", "windowfocus", window, "keydown", "Escape")
            assert viewer.wait(timeout=8) == 0
            print("Viewport passed initial render, live edit, invalid edit, recovery and Escape")
        finally:
            if viewer.poll() is None:
                viewer.kill()
            log.seek(0)
            print(log.read().decode(errors="replace").strip())


if __name__ == "__main__":
    if sys.argv[1:] != ["--inside-xvfb"]:
        subprocess.run(["xvfb-run", "-a", sys.executable, __file__, "--inside-xvfb"],
                       env={**os.environ, "XMODIFIERS": "@im=none"}, check=True, timeout=60)
        sys.exit(0)
    with tempfile.TemporaryDirectory() as temp:
        check(Path(temp) / "Window test.forge")
