"""Exercise first launch, scene isolation and MCP's clean stdout without X11."""
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]


class Launcher(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="Tesseralto test ")
        self.addCleanup(tmp.cleanup)
        self.base = Path(tmp.name) / "Tesseralto demo"
        self.exe = self.base / "tesseralto"
        self.studio = self.base / "studio.forge"
        (self.base / "target/release").mkdir(parents=True)
        (self.base / "examples").mkdir()
        shutil.copy(ROOT / "tesseralto", self.exe)
        shutil.copy(ROOT / "examples/heliarch.forge", self.base / "examples")
        # Record arguments without opening a window or building the app.
        self.stub = self.base / "target/release/tesseralto"
        self.stub.write_text('#!/bin/sh\nprintf "%s\\n" "$@"\n')
        self.stub.chmod(0o755)

    def invoke(self, *args):
        return subprocess.check_output([self.exe, *args], cwd=self.base.parent, text=True)

    def test_viewer_seeds_only_once(self):
        self.assertEqual(self.invoke().splitlines(), ["view", str(self.studio)])
        self.assertEqual(self.studio.read_bytes(), (ROOT / "examples/heliarch.forge").read_bytes())
        self.studio.write_text("")
        self.invoke()
        self.assertEqual(self.studio.read_text(), "")
        self.assertFalse((self.base.parent / "studio.forge").exists())

    def test_explicit_scenes_are_independent(self):
        self.assertEqual(self.invoke("view", "my scene.forge").splitlines(), ["view", "my scene.forge"])
        self.invoke("mcp", "my scene.forge")
        self.invoke("help")
        self.assertFalse(self.studio.exists())

    def test_default_mcp_starts_without_printing_to_stdout(self):
        shutil.copy(ROOT / "target/release/tesseralto", self.stub)
        output = subprocess.check_output([self.exe, "mcp", self.studio], cwd=self.base, input=b"")
        self.assertEqual(output, b"")
        self.assertEqual(self.studio.read_bytes(), (ROOT / "examples/heliarch.forge").read_bytes())


if __name__ == "__main__":
    unittest.main()
