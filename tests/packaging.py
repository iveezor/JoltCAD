"""Run directly for source checks, or supply the archive to verify its contents."""
import hashlib
import importlib.util
import posixpath
import re
from pathlib import Path
import subprocess
import sys
import tarfile
from tempfile import TemporaryDirectory
import unittest


ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("bundle", ROOT / "scripts/package.py")
bundle = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bundle)


class StagedSource(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory(prefix="JoltCAD source ")
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.dest = self.root / "snapshot"
        self.git("init", "-q")
        for name in bundle.REQUIRED:
            path = self.root / name
            path.parent.mkdir(exist_ok=True, parents=True)
            path.write_text("staged file")
        self.git("add", ".")

    def git(self, *args):
        subprocess.run(["git", *args], cwd=self.root, check=True)

    def test_only_staged_inputs(self):
        (self.root / "examples/racer.forge").write_text("local scene")
        (self.root / "studio.forge").write_text("personal studio")
        (self.root / "src/extra.rs").write_text("untracked module")
        self.git("add", "studio.forge")
        files = bundle.snapshot(self.dest, self.root)
        self.assertEqual((self.dest / "examples/racer.forge").read_text(), "staged file")
        self.assertNotIn("studio.forge", files)
        self.assertNotIn("src/extra.rs", files)

    def test_missing_license_stops_packaging(self):
        self.git("rm", "--cached", "-q", "LICENSE")
        with self.assertRaisesRegex(SystemExit, "Missing from Git index: LICENSE"):
            bundle.snapshot(self.dest, self.root)

    def test_excludes_film_and_private_links(self):
        (self.root / "docs/media").mkdir()
        (self.root / "docs/media/play.gif").write_bytes(b"test film")
        (self.root / "README.md").write_text(
            "header\n<!-- film:start -->\ntrailer\n<!-- film:end -->\nfooter\n")
        self.git("add", ".")
        files = bundle.snapshot(self.dest, self.root)
        self.assertEqual((self.dest / "README.md").read_text(), "header\nfooter\n")
        self.assertNotIn("docs/media/play.gif", files)

    def test_rejects_machine_specific_checkout_paths(self):
        (self.root / "README.md").write_text(str(self.root / "working-scene.forge"))
        self.git("add", "README.md")
        with self.assertRaisesRegex(SystemExit, "Local path"):
            bundle.snapshot(self.dest, self.root)

    def test_rejects_symlinks(self):
        (self.root / "examples/linked.forge").symlink_to("racer.forge")
        self.git("add", "examples/linked.forge")
        with self.assertRaisesRegex(SystemExit, "linked.forge"):
            bundle.snapshot(self.dest, self.root)


def verify_archive(path):
    source_only = path.name.endswith("-source.tar.gz")
    expected = path.with_name(path.name + ".sha256").read_text().split()
    with path.open("rb") as stream:
        assert expected == [hashlib.file_digest(stream, "sha256").hexdigest(), path.name]
    executable = "JoltCAD/target/release/joltcad"
    with tarfile.open(path, "r:gz") as archive:
        entries = archive.getmembers()
        names = {entry.name for entry in entries}
        assert len(entries) == len(names), "duplicate archive entries"
        assert all("JoltCAD/" + name in names for name in bundle.REQUIRED)
        assert "JoltCAD/docs/media/play.gif" not in names
        assert "JoltCAD/studio.forge" not in names
        assert {n for n in names if n.startswith("JoltCAD/target/")} == (set() if source_only else {executable})
        for entry in entries:
            name = entry.name
            assert entry.isfile() and name.startswith("JoltCAD/") and ".." not in Path(name).parts, name
            assert not entry.uname and not entry.gname and entry.uid == entry.gid == 0, name
            mode = 0o755 if name in ("JoltCAD/joltcad", "JoltCAD/codex-joltcad", executable) else 0o644
            assert entry.mode == mode, name
            if name.endswith(".md"):
                doc = archive.extractfile(entry).read().decode()
                for href in re.findall(r'(?:\]\(|(?:src|href)=")([^")]+)', doc):
                    ref = href.split("#")[0]
                    if ref and "://" not in ref:
                        dest = posixpath.normpath(posixpath.join(posixpath.dirname(name), ref))
                        assert dest in names or any(n.startswith(dest + "/") for n in names), (name, ref)
        if source_only:
            print(f"Checked {len(entries)} source files and digest for {path.name}")
            return
        def read(name):
            return archive.extractfile(name).read()
        motion = read("JoltCAD/scripts/StudioMotion.luau")
        assert read("JoltCAD/JoltCAD.lua") == b"\n".join([
            motion, b"local joltMotionSource = [==[", motion, b"]==]",
            *(read("JoltCAD/scripts/" + name)
              for name in ("StudioEffects.luau", "StudioPreview.luau", "StudioPlugin.luau"))])
        binary = read(executable)
        assert binary.startswith(b"\x7fELF")
        for folder in [Path.home(), ROOT]:
            if folder != Path("/"):
                assert str(folder).encode() + b"/" not in binary, "build path in release executable"
    print(f"Checked {len(entries)} files and digest for {path.name}")


if __name__ == "__main__":
    if len(sys.argv) == 2 and not sys.argv[1].startswith("-"):
        path = Path(sys.argv[1])
        verify_archive(path)
        if path.name.endswith("-linux-x86_64.tar.gz"):
            source = path.with_name(path.name.replace("-linux-x86_64.", "-source."))
            verify_archive(source)
            with tarfile.open(path) as binary, tarfile.open(source) as tree:
                extra = {"JoltCAD/target/release/joltcad", "JoltCAD/JoltCAD.lua"}
                assert set(binary.getnames()) == set(tree.getnames()) | extra
                for name in tree.getnames():
                    assert binary.extractfile(name).read() == tree.extractfile(name).read(), name
    else:
        unittest.main()
