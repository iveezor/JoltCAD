"""Release binary required. uv run --with tiktoken python scripts/measure.py"""
import json, statistics, subprocess, tempfile, time
from pathlib import Path


def compact(obj):
    return json.dumps(obj,separators=(",",":"))


def stats(name,f,n=200):
    times=[]
    for i in range(n+5):
        t=time.perf_counter_ns()
        f()
        if i>=5: times.append((time.perf_counter_ns()-t)/1000000)
    print(f"{name:<28} n={n:3} median={statistics.median(times):.4f} ms p95={sorted(times)[int(.95*n)-1]:.4f} ms")


def main():
    import tiktoken

    encode = tiktoken.get_encoding("o200k_base").encode
    with tempfile.TemporaryDirectory() as tmp, subprocess.Popen(
            ["target/release/joltcad","mcp",str(Path(tmp)/"test.forge")],
            stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True) as p:
        def send(method,params=None,id=1):
            data=dict(jsonrpc="2.0",method=method,params=params or {})
            if id is not None: data["id"]=id
            p.stdin.write(compact(data)+"\n")
            p.stdin.flush()
            if id is not None:return json.loads(p.stdout.readline())["result"]
        print("protocol",send("initialize",{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"bench","version":"1"}})["protocolVersion"])
        send("notifications/initialized",id=None)
        print("tool listing tokens",len(encode(compact(send("tools/list")))))
        def call(code,**kw):
            r=send("tools/call",dict(name="joltcad",arguments=dict(code=code,**kw)))
            assert not r.get("isError"), r
            return r["content"][0]["text"]
        print("help response tokens",len(encode(call("help"))))
        for topic in ["game","atlas","motion","optimize","studio"]:
            print("help",topic,"response tokens",len(encode(call("help "+topic))))
        planks=Path("examples/planks.forge").read_text().strip()
        py=Path("scripts/bench_blender.py").read_text().strip()
        print("source tokens: bpy",len(encode(py)), "joltcad",len(encode(planks)))
        answer=call(planks)
        print(answer, "response tokens",len(encode(answer)))
        print(call("bounds;check"))
        stats("empty protocol ping",lambda:send("ping"))
        stats("20 objects stats",lambda:call("stats"))
        rev=call("stats").split()[0][4:]
        def build(src):
            nonlocal rev
            rev=call(src,replace=True,rev=rev).split()[0][4:]
        stats("20 planks rebuild",lambda:build(planks))
        stats("one edit + commit",lambda:call("at plank 0 0 0"))
        rev=call("stats").split()[0][4:]
        build(planks)
        stats("two edits batched",lambda:call("move plank 1 0 0;move plank -1 0 0"))
        rev=call("stats").split()[0][4:]
        build(planks)
        stats("two edits separately",lambda:(call("move plank 1 0 0"),call("move plank -1 0 0")))
        rev=call("stats").split()[0][4:]
        radio=Path("examples/radio.forge").read_text()
        stats("radio rebuild",lambda:build(radio),30)
        print(call("check"))
        stats("radio one edit + commit",lambda:call("at needle 1.265 -.955 2.166"))
        stats("radio check",lambda:call("check"),50)
        stats("radio image 640x512",lambda:call("stats",preview=[32,25]),20)
        pip=Path("examples/character.forge").read_text()
        motion=[line for line in pip.splitlines() if line.startswith("track ")]
        keys=[]
        for line in motion:
            _,clip,bone,*values=line.split()
            keys.extend("key "+clip+" "+bone+" "+value.replace(","," ") for value in values)
        print("equivalent motion source tokens and statements",
              "key",len(encode("\n".join(keys))),len(keys),"track",len(encode("\n".join(motion))),len(motion))
        rev=call("stats").split()[0][4:]
        build(pip)
        print(call("rig;clips;studio_check"))
        stats("courier pose + commit",lambda:call("pose wave 1.06"),100)
        stats("courier pose 640x512",lambda:call("stats",preview=[19,10]),20)
        index=iter(range(30))
        stats("courier Studio 3 clips",lambda:call(f"studio courier{next(index)} 20000 @courier"),10)
        rev=call("stats").split()[0][4:]
        build(Path("examples/highpoly.forge").read_text())
        print(call("studio_check"))
        stats("36,864 tri split dry run",lambda:call("studio_check"),20)
        p.stdin.close()


if __name__ == "__main__":
    main()
