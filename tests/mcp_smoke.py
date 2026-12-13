"""Exercise the real stdio transport through the Python MCP SDK."""
import asyncio, base64, json, os, tempfile
from pathlib import Path
from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

async def main():
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp)/"design.forge"
        default = "target/release/joltcad" + (".exe" if os.name == "nt" else "")
        binary = Path(os.environ.get("JOLTCAD_TEST_BIN", default)).resolve(strict=True)
        params = StdioServerParameters(command=str(binary), args=["mcp", str(path)])
        async with stdio_client(params) as (r,w), ClientSession(r,w) as s:
            server = await s.initialize()
            assert server.serverInfo.name == "joltcad"
            tools = (await s.list_tools()).tools
            assert [t.name for t in tools] == ["joltcad"]
            for guidance in (server.instructions, tools[0].description):
                assert "code='done'" in guidance and "code='cancel'" in guidance
            async def request(code, fail=False, **opts):
                reply = await s.call_tool("joltcad", dict(code=code,**opts))
                assert bool(reply.isError) == fail, reply.content[0]
                return reply.content
            r = await request("mat ice aaddff .3 .4;box slab 3 2 .3 .12 :ice;require 1000", preview=[32,25])
            assert base64.b64decode(r[1].data).startswith(b"\x89PNG")
            first = r[0].text.split()[0][4:]
            raw = path.read_bytes()
            await request("done", True, replace=True)
            await request("done;stats", True)
            for action in ("done", "done", "cancel"):
                assert (await request(action))[0].text == f"rev={first} task={action}"
            assert path.read_bytes() == raw
            trial = await request("trial box bay 2 .2 3;region rim bay z max;offset rim 0 0 .002;"
                                  "region_info rim;link bay side @3,0,0;links bay;require", rev=first, preview=[32,25])
            assert "trial (unsaved)" in trial[0].text and "instances=1 side" in trial[0].text
            assert trial[0].text.startswith("rev=" + first) and trial[1].data != r[1].data
            assert raw == path.read_bytes()
            await request("sphere orb 2;bogus fn",True)
            await request("move slab 0 1 0",True, preview=[0,200])
            assert raw == path.read_bytes()
            r = await request("copy slab top @0,0,1;inspect top", rev=first)
            second = r[0].text.split()[0][4:]
            assert first != second
            await request("clear", True, rev=first)
            await request("undo", rev=second)
            assert raw == path.read_bytes()
            row = await request("trial taper kit.cap 0,.5,.5 1,.3,.2;pattern kit.* row grid 3 2 2 3;links kit.cap;require")
            assert "instances=5" in row[0].text and "row.5.cap" in row[0].text
            assert path.read_bytes() == raw
            await request("export sample.glb")
            assert (Path(tmp)/"sample.glb").read_bytes()[:4] == b"glTF"
            await request("export sample.glb",True)
            await request("export ../outside.glb",True)
            await request("sphere moon 1",replace=True,rev=first)
            assert (await request("list"))[0].text.endswith(" moon")
            rev = (await request("stats"))[0].text.split()[0][4:]
            await request("mat clay DD7755;box toy .5 .3 .2 .02 :clay;unwrap * 256 4;require",
                          replace=True, rev=rev)
            await request("uvkit * paint 256 4")
            await request("uvkit * paint 256 4", True)
            (Path(tmp)/"skin.png").write_bytes((Path(tmp)/"paint/base.png").read_bytes())
            r = await request("paintmap * skin.png 4;joint Root - 0 0 0;joint arm Root 0 0 0;"
                              "bind * arm;clip nod 1 loop;track nod arm 0,0,0,0 .5,0,0,45;"
                              "pack demo nod;pose nod .5;studio_check", preview=[12,15])
            assert r[1].mimeType == "image/png"
            await request("studio Package 20000 @demo")
            assert (Path(tmp)/"Package/01_nod.glb").read_bytes()[:4] == b"glTF"
            assert (Path(tmp)/"Package/manifest.json").is_file()
            await request("studio ../outside", True)
            await request("frames nod Frames 3 96 96")
            assert len(list((Path(tmp)/"Frames").glob("*.png"))) == 3
            # Effects are local scene data. No image bytes travel in an edit.
            rev=(await request("stats"))[0].text.split()[0][4:]
            first=await request(
                "box screen 4 .2 2;lighting studio 16 2;panel logo screen front skin.png 1 2 2 4;"
                "hologram gem skin.png 1 -1 1 .8 .8;particles firebox fire -1 -1 0;"
                "light glow -1 -1 .5 FF8030 3 2;require",
                rev=rev, replace=True, preview=[15,18,0])
            start=first[1].data
            saved=path.read_bytes()
            await request("delete screen",True,preview=[15,18,-1])
            assert path.read_bytes()==saved
            assert (await request("effects",preview=[15,18,.36]))[1].data != start
            assert (await request("effects",preview=[15,18]))[1].data == start
            await request("frames fx:1 Timed 4 160 100")
            captures=sorted((Path(tmp)/"Timed").glob("*.png"))
            assert len(captures)==4 and len({f.read_bytes() for f in captures})>1
            check=(await request("glb_check panels=.36"))[0].text
            assert "snapshot.flipbooks=1 logo" in check and "omitted.holograms=1 gem" in check
            await request("export snapshot.glb panels=.36")
            await request("export plain.glb panels=off")
            assert b"panel:logo" in (Path(tmp)/"snapshot.glb").read_bytes()
            assert b"panel:logo" not in (Path(tmp)/"plain.glb").read_bytes()
            await request("export invalid.glb panels=nan",True)
            assert not (Path(tmp)/"invalid.glb").exists() and path.read_bytes()==saved
            await request("studio Showcase")
            delivery=Path(tmp)/"Showcase"
            doc=json.loads((delivery/"Effects.json").read_text())
            assert len(doc["items"])==4 and len(doc["assets"])==1
            assert (delivery/"Effect001.png").read_bytes()==(Path(tmp)/"skin.png").read_bytes()
            assert "buildJoltPreview" in (delivery/"JoltCAD.lua").read_text()
            assert (delivery/"ApplyEffects.luau").is_file()
            active = path.read_bytes()
            info = json.loads((await request("workspace"))[0].text.split(" ",1)[1])
            assert Path(info["scene"])==path and Path(info["launcher"]).is_file()
            assert info["version"]==server.serverInfo.version
            project = Path(tmp)/"other.forge"
            (Path(tmp)/"design.jolt").write_text("box plate 2 1 1;require")
            await request("build ../other.forge design.jolt",True)
            await request("build other.forge design.jolt",True, preview=[0,0])
            assert not project.exists()
            assert "created_rev=" in (await request("build other.forge design.jolt"))[0].text
            await request("build other.forge design.jolt",True)
            await request("shots Cut 2 96 64 0,35,10,1 1,90,18,1.2")
            frames = sorted((Path(tmp)/"Cut").glob("*.png"))
            assert len(frames)==2 and frames[0].read_bytes()!=frames[1].read_bytes()
            assert path.read_bytes()==active
            await request("done")
            print("MCP",server.protocolVersion, "SDK smoke passed")
if __name__=="__main__":
    asyncio.run(main())
