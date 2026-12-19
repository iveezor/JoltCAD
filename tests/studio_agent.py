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

    def test_native_ribbons_need_no_uploaded_assets(self):
        self.fx.update(unit="stud", lighting={"enabled": True}, camera={"fit": 0.81}, assets=[], items=[
            {"kind": "beam", "name": "spark", "from": [0, 1, 0], "to": [4, 1, 0], "width": .15,
             "end_width": 0, "bend": -2, "speed": -1, "color": [0, 200, 255], "end_color": [255, 30, 0], "opacity": 1},
            {"kind": "wave", "name": "echo", "position": [0, 1, 0], "radius": 3, "width": .25,
             "duration": 1, "period": 2, "delay": .1, "color": [255, 80, 36], "opacity": .7},
        ])
        self.save()
        view = {"token": "fixture", "az": 0, "el": 0, "time": .25}
        code = agent.source(self.bundle, False, view)
        data = unpack(code)
        self.assertEqual(data["images"], {})
        self.assertEqual(data["effects"]["items"], self.fx["items"])
        self.assertEqual(data["view"], view)
        self.assertIn((ROOT / "scripts/StudioMotion.luau").read_text(), code)
        self.assertNotIn("untrusted-code-marker", code)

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

    def test_native_frame_crop_and_input_guards(self):
        from PIL import Image
        self.fx.update(lighting={"enabled": True}, camera={"fit": 0.81})
        self.sheet["fps"] = 6
        self.save()
        image = Image.new("RGB", (3072, 1280))
        image.paste((255, 2, 77), (2304, 0, 3072, 320))
        image.save(self.bundle / "Effect001.png")
        view = {"token": "fixture", "az": 0, "el": 0, "time": .5}
        data = unpack(agent.source(self.bundle, False, view))
        img = data["images"]["Effect001.png"]
        self.assertEqual((img["width"], img["height"]), (768, 320))
        self.assertEqual(base64.b64decode(img["rgba"]), bytes([255,2,77,255]) * 768 * 320)
        self.assertEqual(data["effects"]["items"][0]["sheet"]["cols"], 1)
        self.fx["items"].append({"sprite": "wall.png"})
        self.save()
        self.assertEqual(agent.packet(self.bundle, view)["effects"]["items"][0]["sheet"]["cols"], 4)
        with self.assertRaisesRegex(ValueError, "insertion"):
            agent.source(self.bundle, True, view)
        args = self.server + ["--studio-id", "fixture", "--bundle", str(self.bundle), "--native", "frame.png"]
        with redirect_stderr(io.StringIO()):
            for extra in [["--insert"], ["--view", "nan", "0", "0"], ["--view", "10", "91", "1"]]:
                with self.assertRaises(SystemExit):
                    agent.arguments(args + extra)

    def test_native_isolation_and_restore_on_error(self):
        from PIL import Image
        session_info = {"id": "fixture", "mode": "Edit", "file": "User.rbxlx", "persistedToCloud": False}
        view = {"token": "fixture", "az": 0, "el": 0, "time": .25}
        events = []
        class Stage:
            fail = True
            async def call_tool(self, name, args, read_timeout_seconds):
                def text(value):
                    return SimpleNamespace(isError=False, content=[SimpleNamespace(type="text", text=value)])
                if name == "list_roblox_studios":
                    return text(json.dumps({"studios": [session_info]}))
                if name == "get_studio_state":
                    return text("Current Studio Mode: Edit")
                if name == "execute_luau":
                    if args["code"] == "begin":
                        events.append("start")
                        return text('{"inserted":false,"parts":1,"captureId":"fixture","viewport":[4,2]}')
                    assert 'return restoreJoltStage("fixture")' in args["code"]
                    events.append("restore")
                    return text("restored")
                assert name == "screen_capture"
                events.append("capture")
                if self.fail:
                    raise TimeoutError()
                buf = io.BytesIO()
                Image.new("RGB", (4, 2), (128, 32, 12)).save(buf, format="PNG")
                return SimpleNamespace(isError=False, content=[
                    SimpleNamespace(type="image", data=base64.b64encode(buf.getvalue()))])
        stage = Stage()
        dest = self.bundle / "frame.png"
        def capture():
            return asyncio.run(agent.run(stage, "fixture", "begin", False, dest, view))
        with self.assertRaisesRegex(ValueError, "local JoltCADStage"):
            capture()
        self.assertEqual(events, [])
        session_info["file"] = "JoltCADStage.rbxlx"
        with self.assertRaises(TimeoutError):
            capture()
        self.assertEqual(events, ["start", "capture", "restore"])
        self.assertFalse(dest.exists())
        stage.fail = False
        self.assertTrue(capture()["restored"])
        with Image.open(dest) as im:
            self.assertEqual(im.tobytes(), bytes([128, 32, 12]) * 8)
            self.assertEqual(json.loads(im.info["JoltCAD"]), [0, 0, .25])
        with self.assertRaisesRegex(ValueError, "new PNG"):
            capture()
        self.assertEqual(events, ["start", "capture", "restore"] * 2)
        # Live uses the Studio viewport directly, with no screenshot round trips.
        with patch.object(agent.asyncio, "sleep") as sleep:
            result = asyncio.run(agent.run(stage, "fixture", "begin", False, None, dict(view, live=5)))
            sleep.assert_awaited_once_with(5)
        self.assertTrue(result["restored"])
        self.assertEqual(events[6:], ["start", "restore"])

    def test_live_duration_and_mutually_exclusive_operations(self):
        args = self.server + ["--studio-id", "fixture", "--bundle", str(self.bundle)]
        with redirect_stderr(io.StringIO()):
            for extra in [["4"], ["0"], ["601"], ["30", "--native", "frame.png"], ["60", "--insert"]]:
                with self.assertRaises(SystemExit):
                    agent.arguments(args + ["--live"] + extra)
        self.assertEqual(agent.arguments(args + ["--live", "120"]).live, 120)
        with self.assertRaisesRegex(ValueError, "lighting studio"):
            agent.source(self.bundle, False, {"live": 120})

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

    def test_studio_maps_use_separate_sidecars_for_packed_glb_channels(self):
        from PIL import Image

        maps = {"rough": 1, "metal": 2, "normal": 3, "color": 4}
        glb(self.bundle, images=[{}, {}, {}], extras={"joltTextureCount": 4},
            materials=[{"extras": {"joltMaps": maps}}])
        pixels = {"rough": (64, 64, 64), "metal": (176, 176, 176),
                  "normal": (128, 128, 255), "color": (27, 101, 206)}
        for channel, index in maps.items():
            Image.new("RGB", (1, 1), pixels[channel]).save(self.bundle / f"Texture{index:03}.png")
        data = unpack(agent.source(self.bundle, False))
        self.assertEqual(base64.b64decode(data["glb"]), (self.bundle / "Model.glb").read_bytes())
        self.assertEqual(len(data["images"]), 4)
        for channel, index in maps.items():
            tex = data["images"][f"Texture{index:03}.png"]
            self.assertEqual(base64.b64decode(tex["rgba"]), bytes((*pixels[channel], 255)))
        (self.bundle / "Texture004.png").unlink()
        with self.assertRaisesRegex(ValueError, r"Texture004\.png"):
            agent.packet(self.bundle)

    def test_studio_texture_count_must_be_a_bounded_integer(self):
        for count in (True, False, 1.5, "1", None, -1, 2049):
            with self.subTest(count=count):
                glb(self.bundle, images=[], extras={"joltTextureCount": count})
                with self.assertRaisesRegex(ValueError, "Invalid texture count"):
                    agent.packet(self.bundle)
        for extras in (None, [], "4"):
            with self.subTest(extras=extras):
                glb(self.bundle, extras=extras)
                with self.assertRaisesRegex(ValueError, "Invalid texture metadata"):
                    agent.packet(self.bundle)
        glb(self.bundle, images=[{}], extras={"joltTextureCount": 0})
        self.assertEqual(agent.packet(self.bundle)["images"], {})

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
