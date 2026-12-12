"""Exercise the real stdio transport through the Python MCP SDK."""
import asyncio, base64, tempfile
from pathlib import Path
from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

async def main():
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp)/"design.forge"
        params = StdioServerParameters(command=str(Path("target/release/tesseralto").resolve()),args=["mcp", str(path)])
        async with stdio_client(params) as (r,w), ClientSession(r,w) as s:
            server = await s.initialize()
            assert server.serverInfo.name == "tesseralto"
            assert [t.name for t in (await s.list_tools()).tools] == ["tesseralto"]
            async def request(code, fail=False, **opts):
                reply = await s.call_tool("tesseralto", dict(code=code,**opts))
                assert bool(reply.isError) == fail, reply.content[0]
                return reply.content
            r = await request("mat ice aaddff .3 .4;box slab 3 2 .3 .12 :ice;require 1000", preview=[32,25])
            assert base64.b64decode(r[1].data).startswith(b"\x89PNG")
            first = r[0].text.split()[0][4:]
            raw = path.read_bytes()
            await request("sphere orb 2;bogus fn",True)
            await request("move slab 0 1 0",True, preview=[0,200])
            assert raw == path.read_bytes()
            r = await request("copy slab top @0,0,1;inspect top", rev=first)
            second = r[0].text.split()[0][4:]
            assert first != second
            await request("clear", True, rev=first)
            await request("undo", rev=second)
            assert raw == path.read_bytes()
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
            print("MCP",server.protocolVersion, "SDK smoke passed")
if __name__=="__main__":
    asyncio.run(main())
