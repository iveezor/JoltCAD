"""Optional local Studio MCP client. List, validate detached, or explicitly preview."""
import argparse
import asyncio
import base64
from datetime import timedelta
import io
import json
import math
import os
from pathlib import Path
import re
import struct
import sys

SCRIPTS = Path(__file__).resolve().parent
LIMIT = 30 * 1024 * 1024
TOO_LARGE = "Preview exceeds 30 MiB. Split the scene, use mapped image IDs or use the Studio plugin."
SOURCES = ("StudioEffects.luau", "StudioPreview.luau", "StudioPacket.luau")


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def read(path, maximum):
    require(not path.is_symlink() and path.is_file(), f"Expected regular file {path.name}")
    with path.open("rb") as stream:
        data = stream.read(maximum + 1)
    require(len(data) <= maximum, f"{path.name} exceeds size limit. Use the Studio plugin.")
    return data


def encode(data):
    return base64.b64encode(data).decode("ascii")


def image_packet(path, grid=(1, 1), expected=None):
    try:
        from PIL import Image
    except ImportError:
        raise ValueError("Install Pillow for local PNG previews") from None
    raw = read(path, 64 * 1024 * 1024)
    with Image.open(io.BytesIO(raw), formats=["PNG"]) as image:
        w, h = image.size
        cols, rows = grid
        require(max(w, h) <= 4096 and not image.is_animated, "Expected a still PNG up to 4096 px")
        require(expected is None or expected == (w, h), f"PNG dimensions disagree for {path.name}")
        require(w % cols == 0 and h % rows == 0 and cols <= 1024 and rows <= 1024,
                "Cannot preserve the sprite grid")
        rgba = image.convert("RGBA")
    if max(w, h) > 1024:
        # Preserve an exact aspect ratio whenever the pixel grid permits it.
        common = math.gcd(w // cols, h // rows)
        units = 1024 // (max(w, h) // common)
        if units:
            target = (w // common * units, h // common * units)
        else:
            scale = 1024 / max(w, h)
            target = (max(1, round(w * scale / cols)) * cols,
                      max(1, round(h * scale / rows)) * rows)
            target = (min(target[0], 1024 // cols * cols), min(target[1], 1024 // rows * rows))
        rgba = rgba.resize(target, Image.Resampling.LANCZOS)
    return {"width": rgba.width, "height": rgba.height, "rgba": encode(rgba.tobytes())}


def packet(bundle):
    raw = read(bundle / "Model.glb", LIMIT * 3 // 4)
    require(len(raw) >= 28, "Truncated Model.glb")
    magic, version, size, length, kind = struct.unpack_from("<4sIII4s", raw)
    require((magic, version, size, kind) == (b"glTF", 2, len(raw), b"JSON") and
            20 + length + 8 <= len(raw), "Invalid GLB header")
    doc = json.loads(raw[20:20 + length])
    require(doc["asset"]["generator"] == "JoltCAD" and "skins" not in doc and
            "animations" not in doc, "Only static JoltCAD exports. Use Studio File > Import for rigs.")
    result = {"glb": encode(raw), "images": {}}
    total = len(result["glb"])

    def add(name, *args):
        nonlocal total
        require(name not in result["images"], f"Duplicate image {name}")
        item = image_packet(bundle / name, *args)
        total += len(item["rgba"])
        require(total < LIMIT, TOO_LARGE)
        result["images"][name] = item

    for i in range(len(doc.get("images", []))):
        add(f"Texture{i + 1:03}.png")
    path = bundle / "Effects.json"
    if path.exists() or path.is_symlink():
        fx = json.loads(read(path, 4 * 1024 * 1024))
        require(fx.get("schema") == "joltcad.effects.v1" and len(fx["items"]) <= 128 and
                len(fx["assets"]) <= 128, "Unexpected effects schema")
        result["effects"] = fx
        grids = {}
        for item in fx["items"]:
            if "sheet" in item:
                s = item["sheet"]
                a, b = grids.get(s["file"], (1, 1))
                require(all(type(n) is int and 1 <= n <= 1024 for n in (s["cols"], s["rows"])),
                        "Invalid sprite grid")
                grids[s["file"]] = (math.lcm(a, s["cols"]), math.lcm(b, s["rows"]))
        for asset in fx["assets"]:
            name = asset["png"]
            require(re.fullmatch(r"Effect[0-9]{3}\.png", name), "Invalid effect filename")
            if asset.get("id"):
                require(re.fullmatch(r"[1-9][0-9]{0,19}", asset["id"]), "Invalid image asset ID")
                continue
            add(name, grids.get(asset["file"], (1, 1)), (asset["width"], asset["height"]))
    return result


def source(bundle, insert):
    # Only installed project code is executable. The folder supplies GLB, PNG and JSON data.
    trusted = "\n".join((SCRIPTS / name).read_text(encoding="utf-8") for name in SOURCES)
    data = json.dumps(packet(bundle), ensure_ascii=True, allow_nan=False, separators=(",", ":"))
    require(len(data) < LIMIT, TOO_LARGE)
    chunks = ",\n".join(json.dumps(data[i:i + 102400]) for i in range(0, len(data), 102400))
    code = (trusted + '\nlocal http = game:GetService("HttpService")\n'
            'local packet = http:JSONDecode(table.concat({\n' + chunks + '\n}))\n'
            'return http:JSONEncode(previewJoltPacket(packet, ' + ("true" if insert else "false") + '))\n')
    require(len(code.encode("utf-8")) <= LIMIT, TOO_LARGE)
    return code


async def request(session, name, **args):
    reply = await session.call_tool(name, args, read_timeout_seconds=timedelta(seconds=120))
    text = "\n".join(c.text for c in reply.content if c.type == "text")
    require(not reply.isError, f"{name} failed. {text[:500]}")
    return text.strip()


async def run(session, studio_id, code, insert):
    # Studio can take a few seconds to connect to a newly started local bridge.
    for attempt in range(8):
        raw = await request(session, "list_roblox_studios")
        if raw.startswith("{"):
            studios = json.loads(raw)["studios"]
        elif "no roblox studio" in raw.lower():
            studios = []
        else:
            raise ValueError("Unexpected Studio list reply")
        if studios or attempt == 7:
            break
        await asyncio.sleep(1)
    if not studio_id:
        return {"studios": studios}
    matches = [s for s in studios if s.get("id") == studio_id]
    require(len(matches) == 1, "Studio ID not found. List sessions again.")
    require(matches[0]["mode"] == "Edit", "Stop playtesting before importing")
    state = await request(session, "get_studio_state", studio_id=studio_id)
    modes = re.findall(r"(?m)^[ \t]*-?[ \t]*Current Studio Mode:[ \t]*(.*)$", state)
    require([m.strip() for m in modes] == ["Edit"], "Studio must be in Edit mode")
    # Never retry this call automatically. An operation that timed out could have completed.
    reply = await request(session, "execute_luau", studio_id=studio_id, datamodel_type="Edit", code=code)
    try:
        result = json.loads(reply)
    except json.JSONDecodeError:
        raise ValueError("Studio did not return preview counters. " + reply[:300]) from None
    require(isinstance(result, dict) and result.get("inserted") is insert and "parts" in result,
            "Unexpected preview reply. Check the Studio scene before retrying.")
    return result


async def main(args):
    from mcp import ClientSession, StdioServerParameters
    from mcp.client.stdio import stdio_client

    code = source(args.bundle, args.insert) if args.bundle else None
    # The SDK deliberately filters environment variables. Preserve the desktop
    # session identifiers needed by local sandboxed Studio launchers only.
    names = ("XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS", "XDG_CONFIG_HOME")
    env = {key: os.environ[key] for key in names if key in os.environ}
    params = StdioServerParameters(command=str(args.server), args=args.server_arg, env=env)
    async with stdio_client(params) as (reader, writer), ClientSession(reader, writer) as session:
        await session.initialize()
        return await run(session, args.studio_id, code, args.insert)


def arguments(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", type=Path, required=True,
                        help="Absolute path to a trusted local Studio MCP executable")
    parser.add_argument("--server-arg", action="append", default=[], help="Repeat for each server argument")
    parser.add_argument("--studio-id", help="Exact ID from list_roblox_studios")
    parser.add_argument("--bundle", type=Path, help="Static Studio export folder")
    parser.add_argument("--insert", action="store_true", help="Explicitly insert one temporary preview")
    args = parser.parse_args(argv)
    if not args.server.is_absolute() or not args.server.is_file():
        parser.error("--server must be an absolute path to a trusted local executable")
    if bool(args.studio_id) != bool(args.bundle) or (args.insert and not args.studio_id):
        parser.error("Supply --studio-id and --bundle together, or neither to list sessions")
    return args


if __name__ == "__main__":
    try:
        print(json.dumps(asyncio.run(main(arguments())), ensure_ascii=False))
    except Exception as error:
        while isinstance(error, BaseExceptionGroup) and error.exceptions:
            error = error.exceptions[0]
        sys.exit("JoltCAD Studio preview failed. " + str(error)[:600])
