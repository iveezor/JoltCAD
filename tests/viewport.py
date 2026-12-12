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

            def press(key):
                command("xdotool", "windowfocus", window, "keydown", key)
                time.sleep(.18)
                command("xdotool", "keyup", key)

            def changed(frame):
                return capture() != frame

            def stable_solid():
                # Wait for the clay frame itself, even if rendering the
                # previous animated frame took longer than a key press.
                if colored(True):
                    return None
                frame = capture()
                time.sleep(.18)
                return frame if capture() == frame else None

            time.sleep(.3)
            original = capture()
            press("1")
            solid = wait_for(stable_solid, "solid mode did not activate")
            assert solid != original
            press("2")
            wait_for(lambda: colored(True), "Studio mode did not restore color")
            wait_for(lambda: changed(original), "Studio lighting is missing")
            press("3")
            wait_for(lambda: capture() == original, "classic mode did not restore original frame")
            command(BIN, "run", scene, "lighting studio 18;particles lit fire 0 -1 0 35")
            wait_for(lambda: changed(original), "effects did not appear")
            time.sleep(.5)
            lit = capture()
            wait_for(lambda: changed(lit), "live particle layer froze")
            press("1")
            wait_for(lambda: capture() == solid, "expected the original solid frame without FX")
            time.sleep(.4)
            assert capture() == solid, "solid mode still animates"
            press("0")
            wait_for(lambda: changed(solid), "saved Studio mode did not resume")
            command("xdotool", "windowfocus", window, "keydown", "Escape")
            assert viewer.wait(timeout=8) == 0
            print("Viewport passed initial render, live edit, invalid edit, recovery, mode changes, live effects and Escape")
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
