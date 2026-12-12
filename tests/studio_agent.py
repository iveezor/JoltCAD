"""Offline checks for the optional Python MCP route. Never connects to Studio."""
import asyncio
import base64
import importlib.util
import io
import json
from pathlib import Path
import struct
import sys
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from contextlib import redirect_stderr

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("agent", ROOT / "scripts/studio_agent.py")
agent = importlib.util.module_from_spec(spec)
spec.loader.exec_module(agent)


def unpack(code):
    encoded = code.split("local packet = http:JSONDecode(table.concat({\n")[1].split("\n}))")[0]
    return json.loads("".join(json.loads(chunk) for chunk in encoded.split(",\n")))


def mock_server():
    from mcp.server.fastmcp import FastMCP

    server = FastMCP("Local fixture")

    @server.tool()
    def list_roblox_studios() -> str:
        return json.dumps({"studios": [{"id": "fixture", "mode": "Edit"}]})

    @server.tool()
    def get_studio_state(studio_id: str) -> str:
        assert studio_id == "fixture"
        return "- Current Studio Mode: Edit\n- Available DataModels: Edit"

    @server.tool()
    def execute_luau(studio_id: str, datamodel_type: str, code: str) -> str:
        assert studio_id == "fixture" and datamodel_type == "Edit"
        assert base64.b64decode(unpack(code)["glb"])[:4] == b"glTF"
        assert "untrusted-code-marker" not in code
        assert code.endswith(("packet, false))\n", "packet, true))\n"))
        return json.dumps({"inserted": code.endswith("packet, true))\n"), "parts": 3})

    server.run(transport="stdio")


def glb(directory, **extras):
    meta = json.dumps({"asset": {"generator": "JoltCAD"}, **extras}).encode()
    meta += b" " * (-len(meta) % 4)
    data = struct.pack("<4sIII4s", b"glTF", 2, 28 + len(meta), len(meta), b"JSON") + meta
    (directory / "Model.glb").write_bytes(data + struct.pack("<I4s", 0, b"BIN\0"))


class StudioAgent(unittest.TestCase):
    def setUp(self):
        d = TemporaryDirectory(prefix="JoltCAD test bundle ")
        self.addCleanup(d.cleanup)
        self.bundle = Path(d.name)
        glb(self.bundle)
        (self.bundle / "ApplyEffects.luau").write_text("untrusted-code-marker")
        (self.bundle / "JoltCAD.lua").write_text("untrusted-code-marker")
        self.server = ["--server", sys.executable, "--server-arg", str(Path(__file__).resolve()),
                       "--server-arg=--mock-server"]
        self.asset = {"file": "wall.png", "png": "Effect001.png", "id": "", "width": 3072, "height": 1280}
        self.sheet = {"file": "wall.png", "cols": 4, "rows": 4}
        self.fx = {"schema": "joltcad.effects.v1", "items": [{"sheet": self.sheet}], "assets": [self.asset]}

    def save(self):
        (self.bundle / "Effects.json").write_text(json.dumps(self.fx))

    def test_real_sdk_stdio_dispatch(self):
        options = self.server + ["--studio-id", "fixture", "--bundle", str(self.bundle)]
        listed = asyncio.run(agent.main(agent.arguments(self.server)))
        self.assertEqual(listed["studios"][0]["id"], "fixture")
        self.assertFalse(asyncio.run(agent.main(agent.arguments(options)))["inserted"])
        self.assertTrue(asyncio.run(agent.main(agent.arguments(options + ["--insert"])))["inserted"])

    def test_explicit_target_and_server(self):
        with redirect_stderr(io.StringIO()):
            for options in (self.server + ["--insert"], self.server + ["--studio-id", "fixture"],
                            self.server + ["--bundle", str(self.bundle)], ["--server", "relative"]):
                with self.assertRaises(SystemExit):
                    agent.arguments(options)

    def test_state_changes_block_edits(self):
        class Running:
            async def call_tool(self, name, args, read_timeout_seconds):
                reply = {"list_roblox_studios": '{"studios":[{"id":"fixture","mode":"Edit"}]}',
                         "get_studio_state": "- Current Studio Mode: Play\n- Available DataModels: Edit"}[name]
                return SimpleNamespace(isError=False, content=[SimpleNamespace(type="text", text=reply)])

        for studio_id in ("missing", "fixture"):
            with self.assertRaises(ValueError):
                asyncio.run(agent.run(Running(), studio_id, "unused", True))

    def test_only_local_stills_and_static_geometry(self):
        self.asset["png"] = "../unrelated.png"
        self.save()
        with self.assertRaisesRegex(ValueError, "filename"):
            agent.packet(self.bundle)
        glb(self.bundle, skins=[])
        with self.assertRaisesRegex(ValueError, "static"):
            agent.packet(self.bundle)
        (self.bundle / "Model.glb").unlink()
        (self.bundle / "Model.glb").symlink_to(self.bundle / "JoltCAD.lua")
        with self.assertRaisesRegex(ValueError, "regular file"):
            agent.packet(self.bundle)

    def test_asset_id_skips_missing_local_pixels_and_script_text_stays_data(self):
        self.asset["id"] = "123"
        self.fx["note"] = '"\n]==]\nreturn false\n' + "x" * 200_000
        self.save()
        code = agent.source(self.bundle, False)
        data = unpack(code)
        self.assertEqual(data["images"], {})
        self.assertEqual(data["effects"], self.fx)
        self.assertNotIn("untrusted-code-marker", code)
        self.assertNotIn("\nreturn false\n", code)
        self.assertLess(max(map(len, code.splitlines())), 180_000)
        with patch.object(agent, "LIMIT", 180_000), self.assertRaisesRegex(ValueError, "30 MiB"):
            agent.source(self.bundle, False)

    def test_grid_preserving_downsample_and_rgba_texture(self):
        from PIL import Image
        glb(self.bundle, images=[{}])
        self.save()
        Image.new("RGB", (2, 1), (27, 101, 206)).save(self.bundle / "Texture001.png")
        Image.new("RGBA", (3072, 1280), (12, 130, 146, 128)).save(self.bundle / "Effect001.png")
        data = unpack(agent.source(self.bundle, False))
        tex, art = data["images"]["Texture001.png"], data["images"]["Effect001.png"]
        self.assertEqual(base64.b64decode(tex["rgba"]), bytes([27, 101, 206, 255] * 2))
        w, h = art["width"], art["height"]
        self.assertTrue(max(w, h) <= 1024 and w % 4 == h % 4 == 0 and w * 1280 == h * 3072)
        rgba = base64.b64decode(art["rgba"])
        self.assertEqual(len(rgba), w * h * 4)
        self.assertEqual(rgba[3], 128)


if __name__ == "__main__":
    if sys.argv[1:] == ["--mock-server"]:
        mock_server()
    else:
        unittest.main()
