"""Exercise the real stdio transport through the Python MCP SDK."""
import asyncio, base64, io, json, os, tempfile
from pathlib import Path
from PIL import Image, ImageChops, ImageStat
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
                for marker in ("help craft", "landmark", "autorig", "tree", "coat", "remesh", "viewpaint", "marks", "ship", "inspect id"):
                    assert marker in guidance.lower(), marker
                assert len(guidance.encode()) < 850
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
            # Its own file may be written again, one from elsewhere may not.
            await request("export sample.glb")
            (Path(tmp)/"other.glb").write_bytes(b"mine")
            await request("export other.glb",True)
            assert (Path(tmp)/"other.glb").read_bytes() == b"mine"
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
            sheet=await request("help model;help acting;help clarity;help texture",preview="model")
            assert "silhouettes" in sheet[0].text and sheet[1].data != r[1].data
            assert base64.b64decode(sheet[1].data)[16:24]==bytes.fromhex("0000028000000200")
            before=path.read_bytes()
            await request("delete toy",True,preview="model")
            await request("delete toy",True,preview="typo")
            assert path.read_bytes()==before
            draft=await request("trial clip bad 1 loop;track bad arm 0,0,0,0 1,0,90,10;"
                                "match bad .2 @demo;joinclip blend bad .2 @demo;pose blend .3",preview="model")
            assert "Loop bad" in draft[0].text and "match=nod" in draft[0].text
            assert path.read_bytes()==before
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
            # Two mistakes come back together and are corrected by number.
            failed=(await request("box tag .3 .1 .3 @0,0,3;move tagg 1 0 0;ball tag .1",True))[0].text
            assert "command 2 " in failed and "command 3 " in failed and path.read_bytes()==active
            token=failed.split("resume=")[1].split()[0]
            # Corrections, a picture and the end of the task share one request.
            r=await request(f"resume {token} #2 move tag 1 0 0;#3;icon tag Tag.png size=48 samples=2;done",
                            preview=[32,25])
            assert "task=done" in r[0].text and r[1].mimeType=="image/png" and path.read_bytes()!=active
            with Image.open(Path(tmp)/"Tag.png") as icon:
                assert icon.size==(48,48) and icon.mode=="RGBA"
                seen=[icon.getpixel(p) for p in ((0,0),(24,24))]
                assert seen[0][3]==0 and seen[1][3]==255, (seen, r[0].text)
            stopped=(await request("move tag 0 0 .1;icon missing Lost.png size=48;done",True))[0].text
            assert "Not run: done" in stopped and not (Path(tmp)/"Lost.png").exists()
            await request("done")
            # Reconnect with existing work. Even start must ask before touching it.
            retained=path.read_bytes()
        async with stdio_client(params) as (r,w), ClientSession(r,w) as s:
            await s.initialize()
            msg=(await request("start kit a portal",True))[0].text
            assert "project=ask" in msg and "Ask the user" in msg
            assert " accept " not in (await request("trial box b 1 2 3"))[0].text
            assert path.read_bytes()==retained
            current=msg.split()[0][4:]
            info=json.loads((await request("project continue",rev=current))[0].text.split(" ",1)[1])
            assert "objects" in info["summary"] and info["project"]=="confirmed"
            # In a confirmed project start adds to what is there.
            await request("start box extra 1 1 1")
            assert path.read_bytes().startswith(retained)
            both=await request("export both.glb",preview=[20,15])
            assert both[1].mimeType=="image/png" and (Path(tmp)/"both.glb").is_file()
            await request("cancel")
        path=Path(tmp)/"gate.forge"
        params=StdioServerParameters(command=str(binary),args=["mcp",str(path)])
        async with stdio_client(params) as (r,w), ClientSession(r,w) as s:
            await s.initialize()
            for bad in ["start", "start stats", "start export bad.glb", "start clear", "start box slab 1 1 1;require 1"]:
                await request(bad,True)
            await request("start box a 1 1 1",True,preview=[10,12,1,.4])
            assert not path.exists() and not (Path(tmp)/"bad.glb").exists()
            batch="start kit arch portal palette=dusk;fx glow gate 0 0 0 1 FF7929;lighting studio 18"
            r=await request(batch,preview=[18,12,0,1.5])
            assert "flagged=0" in r[0].text and r[1].mimeType=="image/png"
            check=await request("trial fxfocus glow.echo glow.* .25;fxcheck glow.echo .6 18 12")
            assert "primary_px=" in check[0].text
            assert "Solid hides" in (await request("trial lighting solid"))[0].text
            raw=path.read_bytes()
            assert b"kit arch portal" in raw and b"start" not in raw
            async def draft():
                result=await request("trial fxedit glow.* speed 1.2;require",preview=[18,12,.7])
                return "accept "+result[0].text.split(" accept ")[1].split()[0],result[1].data
            change,frame=await draft()
            newer,frame2=await draft()
            assert frame==frame2 and newer!=change
            await request(change,True)
            await request(newer,True,replace=True)
            await request(newer,True,rev="deadbeef")
            assert path.read_bytes()==raw
            saved=await request(newer,preview=[18,12,.7])
            assert saved[1].data==frame and b"fxedit glow.* speed" in path.read_bytes()
            await request(newer,True)
            for op in ["done","cancel","trial broken","unfx glow.echo"]:
                change,_=await draft()
                await request(op,op=="trial broken")
                await request(change,True)
            change,_=await draft()
            path.write_bytes(path.read_bytes()+b"\n// another writer\n")
            before=path.read_bytes()
            await request(change,True)
            assert path.read_bytes()==before
            await request("done")
            await request("camera locked 0 -4 1 0 0 0 35 36 160 100;box reviewPart 1 .2 1",replace=True,
                          rev=(await request("stats"))[0].text.split()[0][4:])
            original=path.read_bytes()
            for cached in ("false","true"):
                sheet=await request("trial move reviewPart .3 0 0",preview="review:locked")
                assert "cached_baseline="+cached in sheet[0].text and "first_ids=reviewPart" in sheet[0].text
                assert base64.b64decode(sheet[1].data)[16:24]==bytes.fromhex("000001e000000064")
            assert path.read_bytes()==original
            await request("accept "+sheet[0].text.split("accept ")[1].split()[0])
            assert path.read_bytes()!=original
            await request("trial move reviewPart .3 0 0",True,preview="review:missing")
        path = Path(tmp)/"hall.forge"
        params = StdioServerParameters(command=str(binary), args=["mcp",str(path)])
        async with stdio_client(params) as (r,w), ClientSession(r,w) as s:
            await s.initialize()
            help_text=(await request("help map;help mascot;help texture;help trim;help pbr"))[0].text
            for command in ("hall", "restyle", "uvkit", "trim", "pbrcheck"):
                assert command in help_text
            batch="start kit lobby hall theme=play wear=2;lighting studio 19;mascot Pip;play Pip.idle"
            built=await request(batch,preview="model")
            assert "flagged=0" in built[0].text and built[1].mimeType=="image/png"
            lens={"eye":[0,-3.45,1.5],"target":[0,2,1.9],"fov":55}
            inside=await request("viewpoint 0,-3.45,1.5 0,2,1.9 55",preview=lens)
            assert inside[1].mimeType=="image/png" and inside[1].data != built[1].data
            # Path traced twice, so the noise may differ a little.
            again=(await request("stats",preview="view"))[1]
            pair=[Image.open(io.BytesIO(base64.b64decode(i.data))).convert("RGB") for i in (inside[1],again)]
            assert pair[0].size==pair[1].size
            gap=ImageStat.Stat(ImageChops.difference(*pair)).mean
            assert max(gap)<2, gap
            await request("viewpoint off",True,preview="view")
            current=path.read_bytes()
            for invalid in ({"fov":0},{"target":lens["eye"]},{"eye":[1,2]},{"x":0}):
                await request("viewpoint off", True, preview={**lens, **invalid})
            await request("viewpoint 0,0,1 0,0,2 55",True)
            assert path.read_bytes()==current and b"viewpoint " in current
            draft=await request("trial mascot Pip restyle look=eerie;play Pip.reach;require",preview="model")
            assert draft[1].data != built[1].data and path.read_bytes()==current
            Image.new("RGB",(32,32),(130,95,120)).save(Path(tmp)/"trim.png")
            await request("mat painted FFFFFF 0 .6 trim.png;trim @lobby.b0.left.panel painted 1 2;require")
            await request("done")
        path = Path(tmp)/"paint.forge"
        params = StdioServerParameters(command=str(binary), args=["mcp",str(path)])
        async with stdio_client(params) as (r,w), ClientSession(r,w) as s:
            await s.initialize()
            await request("start box tile 1 1 .25;unwrap tile 256 4")
            await request("uvkit tile Kit 256 4")
            (Path(tmp)/"skin.png").write_bytes((Path(tmp)/"Kit"/"base.png").read_bytes())
            await request("paintmap tile skin.png 4 512",True)
            seam=await request("paintmap tile skin.png 4 256;seamcheck tile")
            assert "seams=" in seam[0].text
            gray=Path(tmp)/"rough.png"
            Image.new("L",(8,8),100).save(gray)
            Image.new("RGB",(8,8),(128,128,255)).save(Path(tmp)/"normal.png")
            saved=path.read_bytes()
            cmd="trial pbr @tile rough.png - normal.png;pbrcheck tile strict"
            draft=await request(cmd,preview="material")
            assert "bad_normal_texels=0/" in draft[0].text and draft[1].mimeType=="image/png"
            accept="accept "+draft[0].text.split(" accept ")[1].split()[0]
            Image.new("L",(8,8),150).save(gray)
            await request(accept,True)
            assert path.read_bytes()==saved
            r=await request("mat wall EECCAA;pbr wall rough.png - normal.png;materials wall")
            assert "roughMap=8x8 normalMap=8x8" in r[0].text
            await request("done")
            quick=await request("stats", preview="quick")
            assert base64.b64decode(quick[1].data)[16:24]==bytes.fromhex("0000014000000100")
            assert (await request("check",preview="quick"))[1].data==quick[1].data
            trial=await request("trial rotate tile 45 10 0",preview="quick")
            assert quick[1].data!=trial[1].data
            assert (await request("stats",preview="quick"))[1].data==quick[1].data
            saved=await request("rotate tile 45 10 0",preview="quick")
            assert saved[1].data==trial[1].data
            assert (await request("stats",preview="quick"))[1].data==saved[1].data
            await request("done")
        # The manual is cut to the job. A style guide in it is not sent again.
        job = StdioServerParameters(command=str(binary), args=["mcp", str(Path(tmp)/"job.forge")])
        async with stdio_client(job) as (r,w), ClientSession(r,w) as s:
            await s.initialize()
            async def say(code):
                return (await s.call_tool("joltcad", dict(code=code))).content[0].text
            manual = await say("workspace semi vehicle")
            assert "detail ID KIND" in manual and "terrain ID" not in manual and len(manual) < 30_000
            reply = await say("style semi;box a 1 1 1;style")
            assert "style=semi budget" in reply and "pushed shapes" not in reply, reply
        print("MCP",server.protocolVersion, "SDK smoke passed")
if __name__=="__main__":
    asyncio.run(main())
