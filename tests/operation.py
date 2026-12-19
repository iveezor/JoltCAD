"""Exercise serialized, cancellable MCP transactions using actual stdio frames."""
import json
import os
from pathlib import Path
import subprocess
import tempfile

BIN = Path(os.environ.get("JOLTCAD_TEST_BIN", "target/release/joltcad" + (".exe" if os.name == "nt" else ""))).resolve(strict=True)

class Client:
    def __init__(self, path, stats=None):
        self.p = subprocess.Popen([BIN, "mcp", path], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            env={**os.environ, "JOLTCAD_TIMINGS":str(stats or path.parent/"stats.jsonl"),
                 "JOLTCAD_GPU":"off", "JOLTCAD_NO_DESKTOP":"1", "JOLTCAD_NO_UPDATE":"1"})
        self.seq = 0
    def close(self):
        self.p.stdin.close()
        assert self.p.wait(timeout=15)==0
    def send(self, obj):
        self.p.stdin.write(json.dumps(dict(jsonrpc="2.0", **obj)).encode()+b"\n")
        self.p.stdin.flush()
    def read(self):
        line = self.p.stdout.readline()
        assert line, self.p.poll()
        return json.loads(line)
    def call(self, code, fail=False, progress=False, cancel=False, **kwargs):
        self.seq+=1
        params={"name":"joltcad","arguments":dict(code=code,**kwargs)}
        if progress: params["_meta"]={"progressToken":"job"}
        self.send(dict(id=self.seq,method="tools/call",params=params))
        events=[]
        while True:
            msg=self.read()
            if msg.get("method")=="notifications/progress":
                assert msg["params"]["progressToken"]=="job"
                events.append(msg["params"]["progress"])
                if cancel and len(events)==1:
                    self.send(dict(method="notifications/cancelled",params={"requestId": self.seq}))
            else:
                assert msg.get("id")==self.seq, msg
                if progress: assert len(events)>0 and sorted(set(events))==events
                result=msg["result"]
                assert bool(result.get("isError"))==fail, result["content"][0]
                self.meta=result.get("structuredContent",{})
                return result["content"][0]["text"]

def run():
    with tempfile.TemporaryDirectory(prefix="Jolt operations ") as tmp:
        path=Path(tmp)/"draft.forge"
        a=Client(path)
        try:
            first=a.call("start box keepPrivate 1 1 1;camera Main 2 -4 2 0 0 0 50 36 1024 768",metrics=True,client_ms={"generation":21.5,"transport":2})
            assert a.meta["timings"]["client_ms"]["generation"]==21.5
            assert "commit" in a.meta["timings"]["phases_us"]
            before=first.split()[0][4:]
            a.call("stats",fail=True,metrics=True,client_ms={"prompt":"privateText"})
            assert a.meta["timings"]["outcome"]=="error" and a.meta["timings"]["client_ms"] is None
            a.call("stats",fail=True,client_ms={"transport":-1})
            command="move keepPrivate 1 2 3"
            updated=a.call(command,op_id="step-1", rev=before)
            new_rev=updated.split()[0][4:]
            committed=path.read_bytes()
            again=a.call(command,op_id="step-1", rev=before, metrics=True)
            assert a.meta["timings"]["outcome"]=="replayed"
            assert new_rev in again and path.read_bytes()==committed
            assert "conflict" in a.call("move keepPrivate 1 1 1",op_id="step-1", rev=before, fail=True).lower()
            assert new_rev in a.call("receipt step-1")
            path.write_bytes(committed+b"// changed by another client\n")
            a.call("receipt step-1",fail=True)
            assert a.meta["diagnostic"]["code"]=="revision"
            a.call(command,op_id="step-1", rev=before, fail=True)
            assert a.meta["diagnostic"]["code"]=="revision"
            assert path.read_bytes().endswith(b"// changed by another client\n")
            path.write_bytes(committed)
            a.call("bevel keepPrivate 9",fail=True)
            diag=a.meta["diagnostic"]
            assert diag["code"]=="limit" and .499<diag["limit_m"]<=.5 and diag["unit"]=="m" and diag["corner"]
            assert diag["item"]=="keepPrivate" and diag["index"]==1
            a.call("trial move keepPrivate .02 0 0",preview="model",deadline_ms=1, fail=True)
            assert a.meta["diagnostic"]["code"]=="deadline"
            a.call("trace Main unused.png 32 1",progress=True,cancel=True,fail=True,op_id="render")
            assert a.meta["diagnostic"]["code"]=="cancelled"
            assert "cancel" in a.call("receipt render")
            assert not (path.parent/"unused.png").exists()
            a.call("frames fx:1 unused 48 640 480",progress=True,cancel=True,fail=True)
            assert not (path.parent/"unused").exists()
            assert path.read_bytes()==committed
            assert not list(path.parent.glob(".forge-*"))
            assert " objects " in a.call("stats")
        finally:
            a.close()
        b=Client(path)
        try:
            assert new_rev in b.call("receipt step-1")
            b.call("workspace")
            b.call("project continue",rev=new_rev)
            assert new_rev in b.call(command,op_id="step-1", rev=before)
            assert path.read_bytes()==committed
            undone=b.call("undo",rev=new_rev)
            assert before in undone
            assert new_rev in b.call("redo",rev=before)
            assert path.read_bytes()==committed
        finally:
            b.close()
        records=(path.parent/"stats.jsonl").read_text()
        assert all(s not in records for s in ["keepPrivate","step-1", "draft.forge",tmp, "unused.png","privateText"])
        parsed=[json.loads(s) for s in records.splitlines()]
        assert any(r["outcome"]=="cancelled" for r in parsed) and any(r["outcome"]=="ok" for r in parsed)
        assert any(r["cache"]=="warm" for r in parsed)
        assert any(r["cache"]=="cold" for r in parsed)
        for dest in [path, path.parent/"other.jsonl", path.parent/"huge.jsonl"]:
            if dest!=path:
                dest.write_bytes(b'{"v":1,"unix_ms":1,"event":"viewer"}\n'+b' '*(3<<20) if dest.name=="huge.jsonl" else b'{"not":"a log"}\n')
            original=dest.read_bytes()
            c=Client(path,dest)
            try:
                c.call("stats",metrics=True)
            finally:
                c.close()
            assert dest.read_bytes()==original, dest
        print("operations, retries, diagnostics, timings and cancellation passed")
if __name__=="__main__": run()
