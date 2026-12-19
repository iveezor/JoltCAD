"""Validate, preview or compare JoltCAD scenes in Roblox Studio via local MCP."""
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
import secrets
import struct
import sys

SCRIPTS = Path(__file__).resolve().parent
LIMIT = 30 * 1024 * 1024
TOO_LARGE = "Preview exceeds 30 MiB. Split the scene, use mapped image IDs or use the Studio plugin."
# Temporary Edit previews never install a Play script.
SOURCES = ("StudioMotion.luau", "StudioEffects.luau", "StudioPreview.luau", "StudioPacket.luau")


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


def image_packet(path, grid=(1, 1), expected=None, frame=None):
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
        if frame is not None:
            # Crop before the EditableImage limit. One full resolution frame
            # fits where a complete flipbook would have been downsampled.
            w, h = w // cols, h // rows
            x, y = (frame % cols) * w, (frame // cols) * h
            image = image.crop((x, y, x + w, y + h))
            cols = rows = 1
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


def packet(bundle, view=None):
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

    extras = doc.get("extras", {})
    require(isinstance(extras, dict), "Invalid texture metadata")
    count = extras.get("joltTextureCount", len(doc.get("images", [])))
    require(type(count) is int and 0 <= count <= 2048, "Invalid texture count")
    if "joltTextureCount" in extras:
        for i in range(count):
            add(f"Texture{i + 1:03}.png")
    else:
        packed = {doc["textures"][pbr["metallicRoughnessTexture"]["index"]]["source"]
                  for mat in doc.get("materials", [])
                  if "metallicRoughnessTexture" in (pbr := mat.get("pbrMetallicRoughness", {}))}
        for i in range(len(doc.get("images", []))):
            for suffix in (("R", "M") if i in packed else ("",)):
                add(f"Texture{i + 1:03}{suffix}.png")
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
            grid = grids.get(asset["file"], (1, 1))
            size = asset["width"], asset["height"]
            frame = None
            if view and not view.get("live") and grid != (1, 1):
                sheets = [it["sheet"] for it in fx["items"] if it.get("sheet", {}).get("file") == asset["file"]]
                # Shared sheets with different playback or a particle consumer
                # still need the full atlas.
                if all(sh == sheets[0] for sh in sheets) and not any(
                        it.get("sprite") == asset["file"] for it in fx["items"]):
                    fps = sheets[0]["fps"]
                    require(
                        isinstance(fps, (int, float)) and not isinstance(fps, bool)
                        and math.isfinite(fps) and fps >= 0 and math.isfinite(view["time"] * fps),
                        "Invalid sprite playback rate or time",
                    )
                    frame = math.floor(view["time"] * fps) % math.prod(grid)
                    asset.update(width=size[0] // grid[0], height=size[1] // grid[1])
                    for sh in sheets:
                        sh.update(cols=1, rows=1, fps=0)
            add(name, grid, size, frame)
    if view:
        fx = result.get("effects", {})
        require(fx.get("lighting", {}).get("enabled") and "camera" in fx,
                "Set lighting studio and export a fresh Studio bundle with camera data.")
        result["view"] = view
    return result


def source(bundle, insert, view=None):
    # Only installed project code is executable. The folder supplies GLB, PNG and JSON data.
    trusted = "\n".join((SCRIPTS / name).read_text(encoding="utf-8") for name in SOURCES)
    if view:
        require(not insert, "Native capture cannot be combined with insertion")
        trusted += "\n" + (SCRIPTS / "StudioStage.luau").read_text(encoding="utf-8")
    data = json.dumps(packet(bundle, view), ensure_ascii=True, allow_nan=False, separators=(",", ":"))
    require(len(data) < LIMIT, TOO_LARGE)
    chunks = ",\n".join(json.dumps(data[i:i + 102400]) for i in range(0, len(data), 102400))
    arguments = "true" if insert else ("false, captureJoltStage" if view else "false")
    code = (trusted + '\nlocal http = game:GetService("HttpService")\n'
            'local packet = http:JSONDecode(table.concat({\n' + chunks + '\n}))\n'
            'return http:JSONEncode(previewJoltPacket(packet, ' + arguments + '))\n')
    require(len(code.encode("utf-8")) <= LIMIT, TOO_LARGE)
    return code


async def request(session, name, **args):
    reply = await session.call_tool(name, args, read_timeout_seconds=timedelta(seconds=120))
    text = "\n".join(c.text for c in reply.content if c.type == "text")
    require(not reply.isError, f"{name} failed. {text[:500]}")
    return text.strip()


async def run(session, studio_id, code, insert, native=None, view=None):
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
    if view:
        target = matches[0]
        name = (target.get("file") or "").replace("\\", "/").split("/")[-1]
        require(name == "JoltCADStage.rbxlx" and target.get("persistedToCloud") is False
                and not target.get("placeId"), "Native frames require the local JoltCADStage.rbxlx session")
        if native:
            require(not native.exists() and not native.is_symlink(), "Choose a new PNG output path")
        return await capture(session, studio_id, code, view, native)
    return await dispatch(session, studio_id, code, insert)


async def dispatch(session, studio_id, code, insert):
    # Never retry this call automatically. An operation that timed out could have completed.
    reply = await request(session, "execute_luau", studio_id=studio_id, datamodel_type="Edit", code=code)
    try:
        result = json.loads(reply)
    except json.JSONDecodeError:
        raise ValueError("Studio did not return preview counters. " + reply[:300]) from None
    require(isinstance(result, dict) and result.get("inserted") is insert and "parts" in result,
            "Unexpected preview reply. Check the Studio scene before retrying.")
    return result


async def capture(session, studio_id, code, view, path):
    token = view["token"]
    cleanup = (SCRIPTS / "StudioStage.luau").read_text(encoding="utf-8")
    cleanup += "\nreturn restoreJoltStage(" + json.dumps(token) + ")"
    live = view.get("live")
    primary_failed = False
    restored = None
    try:
        result = await dispatch(session, studio_id, code, False)
        require(result.get("captureId") == token, "Stage did not confirm the camera")
        if live:
            print(f"Live in the Studio stage for {live}s. Press Ctrl+C to end early.", file=sys.stderr, flush=True)
            await asyncio.sleep(live)
        else:
            reply = await session.call_tool("screen_capture", {"studio_id": studio_id, "capture_id": token},
                                            read_timeout_seconds=timedelta(seconds=20))
            images = [c for c in reply.content if c.type == "image"]
            require(not reply.isError and len(images) == 1, "Studio did not return a viewport frame")
    except BaseException:
        primary_failed = True
        raise
    finally:
        try:
            restored = await request(session, "execute_luau", studio_id=studio_id, datamodel_type="Edit", code=cleanup)
        except BaseException:
            if not primary_failed:
                raise
    require(restored == "restored", "Capture expired or the stage changed. Retry with an idle viewport.")
    if live:
        return dict(result, live=live, restored=True)
    from PIL import Image, PngImagePlugin
    raw = base64.b64decode(images[0].data, validate=True)
    with Image.open(io.BytesIO(raw), formats=["JPEG", "PNG"]) as im:
        w, h = im.size
        require(max(w, h) <= 4096 and w * h <= 8388608, "Reduce the Studio viewport to at most 8 MP and 4096 per side")
        vw, vh = result["viewport"]
        require(abs(w * vh - h * vw) <= max(vw, vh), "Viewport aspect changed during capture")
        metadata = PngImagePlugin.PngInfo()
        metadata.add_text("JoltCAD", json.dumps([view[k] for k in ("az", "el", "time")]))
        # Store the decoded MCP pixels verbatim, without scaling or color correction.
        output = io.BytesIO()
        im.convert("RGB").save(output, format="PNG", pnginfo=metadata)
    with path.open("xb") as stream:
        stream.write(output.getbuffer())
    result.update(native=str(path), pixels=[w, h], restored=True)
    return result


async def main(args):
    from mcp import ClientSession, StdioServerParameters
    from mcp.client.stdio import stdio_client

    view = None
    if args.native or args.live:
        az, el, seconds = args.view or (32, 25, 0)
        view = dict(az=az % 360, el=el, time=struct.unpack("f", struct.pack("f", seconds))[0],
                    token=secrets.token_hex(16))
        if args.live:
            view["live"] = args.live
    code = source(args.bundle, args.insert, view) if args.bundle else None
    # The SDK deliberately filters environment variables. Preserve the desktop
    # session identifiers needed by local sandboxed Studio launchers only.
    names = ("XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS", "XDG_CONFIG_HOME")
    env = {key: os.environ[key] for key in names if key in os.environ}
    params = StdioServerParameters(command=str(args.server), args=args.server_arg, env=env)
    async with stdio_client(params) as (reader, writer), ClientSession(reader, writer) as session:
        await session.initialize()
        return await run(session, args.studio_id, code, args.insert, args.native, view)


def arguments(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", type=Path, required=True,
                        help="Absolute path to a trusted local Studio MCP executable")
    parser.add_argument("--server-arg", action="append", default=[], help="Repeat for each server argument")
    parser.add_argument("--studio-id", help="Exact ID from list_roblox_studios")
    parser.add_argument("--bundle", type=Path, help="Static Studio export folder")
    stage = parser.add_mutually_exclusive_group()
    stage.add_argument("--live", type=int, metavar="SECONDS", help="Orbit a live preview in the dedicated stage for 5 to 600 seconds")
    stage.add_argument("--native", type=Path, help="Capture an actual Studio frame from JoltCADStage.rbxlx into a new PNG")
    parser.add_argument("--view", type=float, nargs=3, metavar=("AZ", "EL", "SECONDS"),
                        help="Orbit angles and seconds for sheets, holograms, beams and waves in --native (default 32 25 0)")
    parser.add_argument("--insert", action="store_true", help="Explicitly insert one temporary preview")
    args = parser.parse_args(argv)
    if not args.server.is_absolute() or not args.server.is_file():
        parser.error("--server must be an absolute path to a trusted local executable")
    if bool(args.studio_id) != bool(args.bundle) or (args.insert and not args.studio_id):
        parser.error("Supply --studio-id and --bundle together, or neither to list sessions")
    if args.live is not None and (not args.bundle or args.insert or not 5 <= args.live <= 600):
        parser.error("--live needs a session, bundle and 5 to 600 seconds. Omit --insert.")
    if args.native and (not args.bundle or args.insert or args.native.suffix.lower() != ".png"):
        parser.error("--native needs a new PNG, session and bundle. Omit --insert.")
    if args.view and (not args.native or not all(map(math.isfinite, args.view))
                      or not -90 <= args.view[1] <= 90 or not 0 <= args.view[2] <= 3.402823466e38):
        parser.error("--view needs --native, finite angles, elevation -90..90 and nonnegative seconds")
    return args


if __name__ == "__main__":
    try:
        print(json.dumps(asyncio.run(main(arguments())), ensure_ascii=False))
    except KeyboardInterrupt:
        sys.exit("Live preview stopped. The stage also has a backup cleanup timer.")
    except Exception as error:
        while isinstance(error, BaseExceptionGroup) and error.exceptions:
            error = error.exceptions[0]
        sys.exit("JoltCAD Studio preview failed. " + str(error)[:600])
