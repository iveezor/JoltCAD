"""Headless release acceptance checks for an extracted archive or local build."""
import io
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
BIN = Path(sys.argv[1]).resolve() if len(sys.argv)>1 else ROOT / "target/release" / ("joltcad.exe" if os.name=="nt" else "joltcad")


def call(*args, fails=False):
    result = subprocess.run([BIN, *args], capture_output=True, text=True, timeout=120)
    if fails:
        assert result.returncode != 0, result.stdout
        return result.stderr
    assert result.returncode == 0, result.stderr
    return result.stdout


def check_pipe():
    reader, writer = os.pipe()
    os.close(reader)
    with os.fdopen(writer, "wb") as sink:
        result = subprocess.run([BIN, "--help"], stdout=sink, stderr=subprocess.PIPE, timeout=30)
        assert result.returncode == 0 and not result.stderr, result.stderr
    print("Closed CLI output pipe passed")


def check_plate(folder):
    path = folder/"steel.forge"
    normal = Image.new("RGB", (16, 16), (128, 128, 255))
    normal.putpixel((3, 6), (191, 64, 218))
    normal.save(folder/"normal.png")
    rough = Image.new("L", (16, 16), 32)
    rough.paste(212, (8, 0, 16, 16))
    rough.save(folder/"rough.png")
    Image.new("L", (16, 16), 197).save(folder/"metal.png")
    call("run", path, "mat steel A0A0A0 .9 .3;maps steel normal.png rough.png metal.png;"
         "box plate 1 .08 .7 :steel;camera fixed 0 -2 0 0 0 0 49 36 160 96;"
         "lighting studio 15;light key -.5 -1 .5 FFFFFF 4 1;require")
    call("render", path, folder/"a.png", "fixed")
    proof = json.loads(call("proof", path, folder/"a.png", "--camera", "fixed", "--check"))
    assert proof["view"] == "fixed" and proof["meanAbsoluteRgbError"] == 0
    call("run", path, "trace fixed a1.png 2 17")
    call("run", path, "trace fixed a2.png 2 17")
    assert (folder/"a1.png").read_bytes() == (folder/"a2.png").read_bytes()
    assert Image.open(folder/"a1.png").getextrema()[0][0] < 240
    call("studio", path, folder/"plate")
    pack = folder/"plate"
    manifest = json.loads((pack/"manifest.json").read_text())
    part, = manifest["parts"]
    assert Image.open(pack/part["roughnessMap"]).tobytes() == rough.tobytes()
    assert Image.open(pack/part["metalnessMap"]).getextrema() == (197,197)
    assert Image.open(pack/part["normalMap"]).tobytes() == normal.tobytes()
    raw = (pack/"Model.glb").read_bytes()
    magic,version,total,n,tag = struct.unpack_from("<4sIII4s",raw)
    assert (magic,version,total,tag)==(b"glTF",2,len(raw),b"JSON")
    glb=json.loads(raw[20:20+n])
    mat,=glb["materials"]

    def image(slot):
        index=glb["textures"][slot["index"]]["source"]
        view=glb["bufferViews"][glb["images"][index]["bufferView"]]
        start=28+n+view.get("byteOffset",0)
        return Image.open(io.BytesIO(raw[start:start+view["byteLength"]]))

    assert image(mat["normalTexture"]).tobytes()==normal.tobytes()
    pbr=mat["pbrMetallicRoughness"]
    assert pbr["metallicFactor"]==pbr["roughnessFactor"]==1
    mr=image(pbr["metallicRoughnessTexture"])
    assert mr.getchannel("G").tobytes()==rough.tobytes() and mr.getchannel("B").getextrema()==(197,197)
    original=path.read_bytes()
    Image.new("L",(3,5),17).save(folder/"bad.png")
    assert "matching dimensions" in call("run",path,"maps steel - rough.png bad.png",fails=True)
    assert path.read_bytes()==original
    call("run",path,"maps steel - - -;mat steel A0A0A0 .9 .3")
    call("render",path,folder/"b.png","fixed")
    assert Image.open(folder/"a.png").tobytes()!=Image.open(folder/"b.png").tobytes()
    print("Plate material channels, saved camera, deterministic trace and rollback passed")


def check_scattering(folder):
    path = folder/"wax.forge"
    call("run", path, "mat wax FFFFFF;box plate 1 .04 1 :wax;bevel plate .01;"
         "camera front 0 -2 0 0 0 0 45 36 80 80;lighting studio 0 0;"
         "light back 0 .5 0 FF4400 2 4;require")
    for name, radius in [("thin", .2), ("short", .001)]:
        call("run", path, f"subsurface wax 1 {radius}")
        call("run", path, f"trace front {name}.png 2 17 0")
    with Image.open(folder/"thin.png") as thin, Image.open(folder/"short.png") as short:
        assert thin.getpixel((40,40))[0] > short.getpixel((40,40))[0] + 25
    print("Thickness-dependent transmission and bevel passed")


def check_workshop(folder):
    scene=folder/"working.forge"
    scene.write_bytes((ROOT/"examples/workshop.forge").read_bytes())
    assert "flagged=0" in call("run",scene,"require;studio_check")
    call("render",scene,folder/"before.png","close")
    call("run",scene,"reshape sign.title text .49 .073 .004 STOCK;reshape sign.subtitle text .49 .073 .004 ROOM;require")
    call("render",scene,folder/"after.png","close")
    a,b=[Image.open(folder/(s+".png")) for s in ("before","after")]
    assert a.size==b.size==(640,360) and a.tobytes()!=b.tobytes()
    call("studio",scene,folder/"workshop")
    call("run",folder/"detail.forge","box low 1 1 1;box high 1 1 1 .01;unwrap low 128 4;bake low high 128 .05;require")
    call("run",folder/"lod.forge","sphere ball .5 48 24;require")
    call("run",folder/"lod.forge","lod ball levels 1200 500")
    for name in ("Level0.glb","Level1.glb"):
        assert (folder/"levels"/name).read_bytes()[:4]==b"glTF"
    print("Workshop, fitted lettering, normal bake and separate LODs passed")


if __name__=="__main__":
    check_pipe()
    with tempfile.TemporaryDirectory(prefix="JoltCAD release ") as tmp:
        check_plate(Path(tmp))
        check_workshop(Path(tmp))
        check_scattering(Path(tmp))
