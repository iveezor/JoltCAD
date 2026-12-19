"""Restore a fixture's author-specified emission through JoltCAD, validate native GLB.

Reads the optional local comparison fixture. Never mutates or post-processes a GLB.
"""
import argparse
import json
import pathlib
import shutil
import struct
import subprocess
from math import dist

def glb(path):
    raw=path.read_bytes()
    assert struct.unpack_from("<4sII",raw)==(b"glTF",2,len(raw))
    size=struct.unpack_from("<I",raw,12)[0]
    return json.loads(raw[20:20+size]),raw[28+size:]

def validate(binary,fixture,out):
    out.mkdir(parents=True,exist_ok=False)
    source=out/"sword.forge"
    shutil.copyfile(fixture/"source.forge",source)
    palette=json.loads((fixture/"materials.json").read_text())
    emitters={k:d for k,d in palette.items() if d["emission"]>0}
    def run(*args):
        return subprocess.run([binary,*args],capture_output=True,text=True,check=True).stdout
    script=";".join(f"emission {name} {data['srgb']} {data['emission']}" for name,data in emitters.items())
    run("run",source,script+";require")
    run("run",source,"export sword.glb")
    out_glb=out/"sword.glb"
    data,binary_data=glb(out_glb)
    # model.glb is the author-labeled native geometry. finished.glb adds
    # Blender-generated UV layouts and textures to that separate mesh.
    comparison,original=glb(fixture/"model.glb")
    native={mat["name"]:mat for mat in data["materials"]}
    assert len(native)==len(data["materials"])==len(palette)==24
    assert {k for k,m in native.items() if m.get("emissiveFactor")}==set(emitters)
    assert len(emitters)==9
    assert all(k==m["extras"]["joltMaterialId"] for k,m in native.items())
    for old in comparison["materials"]:
        new=native[old["name"]]
        assert dist(old.get("emissiveFactor",[0.]*3),new.get("emissiveFactor",[0.]*3))<1e-5
        ex=old.get("extensions",{})
        actual=new.get("extensions",{})
        assert ex.keys()==actual.keys()
        for key, value in ex.items():
            assert key=="KHR_materials_emissive_strength"
            assert abs(value["emissiveStrength"]-actual[key]["emissiveStrength"])<=1e-6
    assert binary_data==original
    result=dict(materials=len(native),emitters=len(emitters),geometry_identical=True,bytes=out_glb.stat().st_size)
    (out/"report.json").write_text(json.dumps(result,indent=2)+"\n")
    print(result)
if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out",type=pathlib.Path)
    parser.add_argument("--binary",type=pathlib.Path,default=pathlib.Path("target/release/joltcad"))
    parser.add_argument("--fixture",type=pathlib.Path,default=pathlib.Path("dist/Showdown/sword/joltcad"))
    options=parser.parse_args()
    validate(options.binary,options.fixture,options.out)
