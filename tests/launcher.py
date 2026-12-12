"""Exercise first launch, scene isolation and MCP's clean stdout without X11."""
import os
from pathlib import Path
import tomllib
import shutil
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]


class Launcher(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="JoltCAD test ")
        self.addCleanup(tmp.cleanup)
        self.base = Path(tmp.name) / "JoltCAD demo"
        self.exe = self.base / "joltcad"
        self.studio = self.base / "studio.forge"
        (self.base / "target/release").mkdir(parents=True)
        (self.base / "examples").mkdir()
        shutil.copy(ROOT / "joltcad", self.exe)
        shutil.copy(ROOT / "examples/racer.forge", self.base / "examples")
        # Record arguments without opening a window or building the app.
        self.stub = self.base / "target/release/joltcad"
        self.stub.write_text('#!/bin/sh\nprintf "%s\\n" "$@"\n')
        self.stub.chmod(0o755)

    def invoke(self, *args):
        return subprocess.check_output([self.exe, *args], cwd=self.base.parent, text=True)

    def test_default_from_another_directory(self):
        self.assertEqual(self.invoke("workspace").strip(), str(self.studio))
        self.assertFalse(self.studio.exists())
        for mode in ("view", "mcp"):
            self.assertEqual(self.invoke(mode).splitlines(), [mode, str(self.studio)])
        self.assertTrue(self.studio.is_file())

    def test_viewer_seeds_only_once(self):
        self.assertEqual(self.invoke().splitlines(), ["view", str(self.studio)])
        self.assertEqual(self.studio.read_bytes(), (ROOT / "examples/racer.forge").read_bytes())
        self.studio.write_text("")
        self.invoke()
        self.assertEqual(self.studio.read_text(), "")
        self.assertFalse((self.base.parent / "studio.forge").exists())

    def test_explicit_scenes_are_independent(self):
        self.assertEqual(self.invoke("view", "my scene.forge").splitlines(), ["view", "my scene.forge"])
        self.invoke("mcp", "my scene.forge")
        self.invoke("help")
        self.assertFalse(self.studio.exists())

    def test_dot_relative_view_seeds_the_shared_demo(self):
        subprocess.check_output([self.exe, "view", "./studio.forge"], cwd=self.base)
        self.assertEqual(self.studio.read_bytes(), (ROOT / "examples/racer.forge").read_bytes())

    def test_source_updates_rebuild_in_checkout_only(self):
        cargo = self.base / "cargo"
        cargo.write_text('#!/bin/sh\npwd\n')
        cargo.chmod(0o755)
        env = {"PATH": str(self.base) + os.pathsep + os.defpath}
        (self.base / "src").mkdir()
        (self.base / "src/main.rs").touch()
        os.utime(self.stub, (1, 1))
        def run():
            return subprocess.run([self.exe, "help"], cwd=self.base.parent, env=env,
                                  capture_output=True, text=True, check=True)
        self.assertEqual(run().stderr, "")
        (self.base / ".git").mkdir()
        result = run()
        self.assertEqual(result.stderr.strip(), str(self.base))
        self.assertEqual(result.stdout, "help\n")
        # A change confined to a nested module must also invalidate the binary.
        os.utime(self.stub, (2_000_000_000, 2_000_000_000))
        self.assertEqual(run().stderr, "")
        for module in ("scene/sockets.rs", "rig/reduce.rs", "view/overlay/energy.rs"):
            source = self.base / "src" / module
            source.parent.mkdir(parents=True)
            source.touch()
            os.utime(source, (2_000_000_010, 2_000_000_010))
            self.assertEqual(run().stderr.strip(), str(self.base))
            source.unlink()

    def test_codex_launcher_handles_spaces_quotes_and_cdpath(self):
        root = self.base.parent / 'demo "42"'
        root.mkdir()
        shutil.copy(ROOT / "codex-joltcad", root)
        stub = root / "codex"
        stub.write_text(self.stub.read_text())
        stub.chmod(0o755)
        other = self.base / root.name
        other.mkdir()
        env = {"CDPATH": str(self.base), "PATH": str(root) + os.pathsep + os.defpath}
        args = subprocess.check_output([root.name + "/codex-joltcad", "hello world"],
                                       cwd=root.parent, env=env, text=True).splitlines()
        self.assertEqual(args[::2], ["-c", "-c", "hello world"])
        cfg = tomllib.loads("\n".join(args[1::2]))["mcp_servers"]["joltcad"]
        self.assertEqual(cfg["command"], str(root / "joltcad"))
        self.assertEqual(cfg["args"], ["mcp"])

    def test_default_mcp_starts_without_printing_to_stdout(self):
        shutil.copy(ROOT / "target/release/joltcad", self.stub)
        output = subprocess.check_output([self.exe, "mcp", self.studio], cwd=self.base, input=b"")
        self.assertEqual(output, b"")
        self.assertEqual(self.studio.read_bytes(), (ROOT / "examples/racer.forge").read_bytes())


if __name__ == "__main__":
    unittest.main()
