"""Exercise an extracted desktop ZIP from a different working directory."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def gui(app, env):
    if sys.platform == "darwin":
        available = subprocess.check_output(
            ["swift", "-e", 'import Metal; print(MTLCreateSystemDefaultDevice() != nil)'], text=True)
        if available.strip() != "true":
            print("No Metal device on this host. Skipping live viewport only.")
            return
    with subprocess.Popen([app], env=env) as process:
        try:
            for _ in range(40):
                time.sleep(0.25)
                if process.poll() is not None:
                    raise RuntimeError(f"Desktop exited early with {process.returncode}")
                if os.name == "nt":
                    import ctypes
                    user = ctypes.windll.user32
                    user.FindWindowW.restype = ctypes.c_void_p
                    handle = user.FindWindowW(None, "studio.forge")
                    pid = ctypes.c_ulong()
                    if handle:
                        user.GetWindowThreadProcessId(ctypes.c_void_p(handle), ctypes.byref(pid))
                        if pid.value == process.pid:
                            break
            else:
                if os.name == "nt":
                    raise RuntimeError("Missing JoltCAD window")
            print("Native viewport launch passed")
        finally:
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=8)
                except subprocess.TimeoutExpired:
                    process.kill()


def verify(folder, version):
    windows = os.name == "nt"
    cli = folder / ("joltcad-cli.exe" if windows else "joltcad")
    app = folder / ("JoltCAD.exe" if windows else "JoltCAD.app/Contents/MacOS/joltcad")

    def call(*args):
        return subprocess.check_output([cli, *args], text=True, timeout=90).strip()

    assert call("--version") == f"joltcad {version}"
    assert Path(call("workspace")) == Path.home() / "JoltCAD/studio.forge"
    scene = folder / "examples/prism/Station.forge"
    with tempfile.TemporaryDirectory() as tmp:
        image = Path(tmp) / "test.png"
        call("render", scene, image, "320", "180")
        assert image.read_bytes()[:8] == b"\x89PNG\r\n\x1a\n"
        studio = Path(tmp) / "Studio export"
        call("studio", scene, studio)
        assert (studio / "Model.glb").read_bytes()[:4] == b"glTF"
        assert (studio / "JoltCAD.lua").read_bytes() == (folder / "JoltCAD.lua").read_bytes()
        assert (studio / "Effect001.png").read_bytes() == (scene.parent / "Alpenglow.png").read_bytes()
        assert (studio / "Effects.json").is_file()
    subprocess.run([sys.executable, folder / "tests/mcp_smoke.py"], check=True, timeout=120,
                   env={**os.environ, "JOLTCAD_TEST_BIN": str(cli)})
    # Run the actual first-launch path with an isolated user profile. A second
    # launch through stdio must share that project and preserve modifications.
    with tempfile.TemporaryDirectory(prefix="Demo home ") as home:
        env = {**os.environ, "HOME": home, "USERPROFILE": home}
        path = Path(home) / "JoltCAD/studio.forge"
        def location():
            return Path(subprocess.check_output([cli, "workspace"], env=env, text=True).strip())
        assert location() == path and not path.exists()
        gui(app, env)
        if not path.exists() and sys.platform == "darwin":
            # Headless Mac runners without Metal can still exercise first launch via MCP.
            subprocess.run([cli, "mcp"], env=env, input=b"", timeout=30, check=True)
        assert path.read_bytes() == (folder / "examples/racer.forge").read_bytes()
        project = b"box demo 1 1 1"
        path.write_bytes(project)
        subprocess.run([cli, "mcp"], env=env, input=b"", timeout=30, check=True)
        assert path.read_bytes() == project
        print("Shared first launch and upgrade preservation passed")


if __name__ == "__main__":
    verify(Path(sys.argv[1]).resolve(), sys.argv[2])
