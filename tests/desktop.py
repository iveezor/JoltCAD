"""Exercise an extracted desktop ZIP from a different working directory."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def gui(app, env, location, path):
    if sys.platform == "darwin":
        available = subprocess.check_output(
            ["swift", "-e", 'import Metal; print(MTLCreateSystemDefaultDevice() != nil)'], text=True)
        if available.strip() != "true":
            print("No Metal device on this host. Skipping live viewport only.")
            return False
    with subprocess.Popen([app], env=env) as process:
        try:
            for _ in range(40):
                time.sleep(0.25)
                if process.poll() is not None:
                    raise RuntimeError(f"Desktop exited early with {process.returncode}")
                if not path.is_file():
                    continue
                if os.name == "nt":
                    import ctypes
                    user = ctypes.windll.user32
                    user.FindWindowW.restype = ctypes.c_void_p
                    handle = user.FindWindowW(None, path.name)
                    pid = ctypes.c_ulong()
                    if handle:
                        user.GetWindowThreadProcessId(ctypes.c_void_p(handle), ctypes.byref(pid))
                        if pid.value != process.pid:
                            continue
                    else:
                        continue
                if location() == path:
                    break
            else:
                raise RuntimeError(f"Missing JoltCAD window or active path for {path.name}")
            assert path.read_bytes() == b""
            print("Native viewport launch passed", path.name)
            return True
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
    subprocess.run([sys.executable, folder / "tests/release_smoke.py", cli], check=True, timeout=240)
    subprocess.run([sys.executable, folder / "tests/platform_smoke.py", cli], check=True, timeout=360)
    subprocess.run([sys.executable, folder / "tests/operation.py"], check=True, timeout=180,
                   env={**os.environ, "JOLTCAD_TEST_BIN": str(cli)})
    with tempfile.TemporaryDirectory(prefix="Compact install ") as tmp:
        dest = Path(tmp) / "Runtime"
        subprocess.run([sys.executable, folder / "scripts/runtime.py", folder, dest], check=True)
        assert not (dest / "examples").exists()
        assert (dest / "JoltCAD.lua").read_bytes() == (folder / "JoltCAD.lua").read_bytes()
        if not windows:
            subprocess.run(["codesign", "--verify", "--strict", "--deep", dest / "JoltCAD.app"], check=True)
        subprocess.run([sys.executable, folder / "tests/mcp_smoke.py"], check=True, timeout=120,
                       env={**os.environ, "JOLTCAD_TEST_BIN": str(dest / cli.name)})
        subprocess.run([sys.executable, folder / "tests/platform_smoke.py", dest / cli.name,
                        "--compact"], check=True, timeout=180)
        print("Compact runtime passed")
    # Use isolated project and cache roots. No test may select an outside viewer.
    with tempfile.TemporaryDirectory(prefix="Project home ") as home:
        base = Path(home)
        env = {**os.environ, "HOME": home, "USERPROFILE": home,
               "LOCALAPPDATA": str(base / "Local"), "XDG_CACHE_HOME": str(base / "cache"),
               "JOLTCAD_NO_UPDATE": "1", "JOLTCAD_NO_DESKTOP": "1"}
        folder = base / "JoltCAD" / "Projects"
        headless = folder / "Headless.forge"
        legacy = base / "JoltCAD" / "studio.forge"
        project = b"box demo 1 1 1"
        legacy.parent.mkdir()
        legacy.write_bytes(project)

        def location():
            return Path(subprocess.check_output([cli, "workspace"], env=env, text=True, timeout=10).strip())

        assert location() == headless and not headless.exists()
        first = folder / "Untitled-001.forge"
        if gui(app, env, location, first):
            first.write_bytes(project)
            assert gui(app, env, location, folder / "Untitled-002.forge")
            assert first.read_bytes() == project
        assert location() == headless
        # Also exercise the real MCP binary on headless Macs without Metal.
        headless.write_bytes(project)
        requests = [
            {"jsonrpc":"2.0", "id":1, "method":"initialize", "params":{}},
            {"jsonrpc":"2.0", "id":2, "method":"tools/call",
             "params":{"name":"joltcad","arguments":{"code":"workspace"}}},
            {"jsonrpc":"2.0", "id":3, "method":"tools/call",
             "params":{"name":"joltcad","arguments":{"code":"delete demo"}}},
        ]
        replies = subprocess.check_output([cli, "mcp"], env=env, timeout=30, text=True,
                                            input="".join(json.dumps(r)+"\n" for r in requests))
        _, info, edit = [json.loads(line)["result"] for line in replies.splitlines()]
        state = json.loads(info["content"][0]["text"].split(" ",1)[1])
        assert Path(state["scene"]) == headless and state["project"] == "ask"
        assert edit["isError"] and headless.read_bytes() == legacy.read_bytes() == project
        print("Fresh project routing and existing work preservation passed")


if __name__ == "__main__":
    verify(Path(sys.argv[1]).resolve(), sys.argv[2])
