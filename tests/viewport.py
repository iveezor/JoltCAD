"""Launch an isolated X server for the interactive viewport smoke test."""
import os
from contextlib import contextmanager
from pathlib import Path
import subprocess
import tempfile
import time
import sys
import struct
import json
import zlib

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "target/release/joltcad"


def command(*args):
    return subprocess.check_output(args, timeout=10)


def wait_for(condition, message):
    deadline = time.monotonic() + 12
    while time.monotonic() < deadline:
        value = condition()
        if value:
            return value
        time.sleep(.10)
    raise AssertionError(message)


@contextmanager
def mcp(scene, env):
    with subprocess.Popen([BIN, "mcp", *([scene] if scene else [])], env=env, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE) as server:
        def send(method, request_id=None, **params):
            msg = dict(jsonrpc="2.0", method=method, params=params)
            if request_id is not None:
                msg["id"] = request_id
            server.stdin.write((json.dumps(msg) + "\n").encode())
            server.stdin.flush()
            if request_id is not None:
                reply = json.loads(server.stdout.readline())
                assert reply["id"] == request_id and "error" not in reply
                return reply["result"]
        try:
            send("initialize", 1, protocolVersion="2025-11-25")
            yield server, send
        finally:
            if server.poll() is None:
                server.stdin.close()
                assert server.wait(timeout=5) == 0


def check_connection(scene, env, capture, click, press, window):
    # Only the pill animates when idle. Calls also light the four edges.
    idle = capture()
    def pill(image):
        px = image[-(1120 * 800 * 4):]
        return b"".join(px[(y*1120+453)*4:(y*1120+667)*4] for y in range(721,776))

    def edges(image):
        px = image[-1120*800*4:]
        return [px[(1120*y+x)*4+1] for x,y in ((560, 0),(560,799),(0,400),(1119,400))]

    def lit(image):
        return all(g > base+7 for g,base in zip(edges(image),edges(idle)))

    with mcp(scene.with_name("Other.forge"), env) as (_, other), mcp(scene, env) as (server, send):
        other("notifications/initialized")
        other("tools/call", 2, name="joltcad", arguments={"code":"stats"})
        send("ping", 2)
        time.sleep(.35)
        assert pill(capture()) != pill(idle), "initialize alone did not light the pill"
        send("notifications/initialized")
        wait_for(lambda: pill(capture()) != pill(idle), "no connection feedback")
        time.sleep(.55)
        connected = capture()
        assert connected[:-100*1120*4] == idle[:-100*1120*4]
        wait_for(lambda: pill(capture()) != pill(connected), "idle glow froze")
        send("ping", 3)
        send("tools/list", 4)
        time.sleep(.32)
        assert edges(capture()) == edges(idle), "heartbeat lit up the frame"
        with mcp(scene, env) as (_, second):
            second("notifications/initialized")
            server.kill()
            server.wait(timeout=5)
            time.sleep(.65)
            assert pill(capture()) != pill(idle), "closing one client disconnected the other"
            old = scene.read_bytes()
            reply = second("tools/call", 3, name="joltcad", arguments={"code":"trial move car 1 0 0;require"})
            assert not reply.get("isError") and scene.read_bytes() == old
            wait_for(lambda: lit(capture()), "short trial did not light all four edges")
            time.sleep(.32)
            working = capture()
            # Check a full strip across the model while the border is active.
            span = slice(-401*1120*4+160, -400*1120*4-160)
            assert working[span] == idle[span]
            assert pill(working) != pill(connected)
            time.sleep(2.25)
            assert lit(capture()), "planning gap cleared the active task"
            second("ping", 5)
            second("tools/list", 6)
            invalid = second("tools/call", 7, name="joltcad", arguments={"code":"done", "replace":False})
            assert invalid["isError"]
            time.sleep(.8)
            assert lit(capture()), "invalid finish cleared the active task"
            with mcp(scene, env) as (_, third):
                third("notifications/initialized")
                third("tools/call", 2, name="joltcad", arguments={"code":"stats"})
                done = second("tools/call", 8, name="joltcad", arguments={"code":"done"})
                assert done["content"][0]["text"].endswith(" task=done")
                time.sleep(.85)
                assert lit(capture()), "one client finished another client's task"
                third("tools/call", 3, name="joltcad", arguments={"code":"done"})
                wait_for(lambda: edges(capture()) == edges(idle), "done left activity glow on")
            assert scene.read_bytes() == old
            assert pill(capture()) != pill(idle), "lost connection when work finished"
            second("tools/call", 9, name="joltcad", arguments={"code":"stats"})
            wait_for(lambda: lit(capture()), "fast query was missed")
            click(556, 749)
            assert capture()[:-100*1120*4] != idle[:-100*1120*4], "connected setup is inaccessible"
            press("Escape")
            command("xdotool", "mousemove", "--window", window, "610", "470")
            press("Tab")
            time.sleep(.35)
            hidden = capture()
            assert edges(hidden) == edges(idle), "Tab left the activity border visible"
            time.sleep(.30)
            assert capture() == hidden, "hidden controls still animate"
            press("Tab")
            wait_for(lambda: pill(capture()) != pill(hidden), "Tab did not restore pill")
        wait_for(lambda: capture() == idle, "last disconnect left stale glow")
    with mcp(scene, env) as (server, send):
        send("notifications/initialized")
        wait_for(lambda: capture() != idle, "reconnection was missed")
        time.sleep(.45)
        send("tools/call", 2, name="joltcad", arguments={"code":"stats"})
        wait_for(lambda: lit(capture()), "no glow on second connection")
        server.kill()
        server.wait(timeout=5)
        wait_for(lambda: capture() == idle, "killed MCP server left the scene connected")
    print("Connection handshake, active frame, planning gaps, explicit completion, setup, multiple clients, Tab and crash recovery passed")


def check_projects(home):
    env = {**os.environ, "HOME":str(home), "XDG_CACHE_HOME":str(home/"cache"),
           "JOLTCAD_NO_UPDATE":"1"}
    projects=home/"JoltCAD/Projects"
    legacy=home/"studio.forge"
    legacy.write_text("box existing 1 1 1")
    def active():
        return Path(subprocess.check_output([BIN,"workspace"],env=env,text=True).strip())
    def run(send,code,fail=False,**kw):
        reply=send("tools/call", 2, name="joltcad", arguments=dict(code=code,**kw))
        assert bool(reply.get("isError"))==fail,reply
        return reply["content"][0]["text"]
    def workspace(send,code="workspace",**kw):
        rev,data=run(send,code,**kw).split(" ",1)
        return rev[4:],json.loads(data)
    with mcp(None,env) as (_,send), subprocess.Popen([BIN],env=env,cwd=home) as viewer:
        try:
            a,b,c=[projects/f"Untitled-{i:03}.forge" for i in (1,2,3)]
            wait_for(lambda: active()==a, "first launch did not select blank file")
            window=command("xdotool","search","--sync","--onlyvisible","--pid",str(viewer.pid),
                           "--name","^Untitled-001[.]forge$").splitlines()[0]
            def pill():
                frame=command("xwd","-silent","-id",window)[-1120*800*4:]
                return frame[722*1120*4:776*1120*4]
            time.sleep(.6)
            idle=pill()
            wait_for(lambda: pill()!=idle,"pre-connected MCP missed blank window")
            assert a.read_bytes()==b""
            assert workspace(send)[1]["project"]=="blank"
            run(send,"box kept 2 2 2")
            run(send,"done")
            raw=a.read_bytes()
            with mcp(None,env) as (_,next_client):
                rev,state=workspace(next_client)
                assert state["project"]=="ask" and Path(state["scene"])==a
                assert "Ask the user" in run(next_client,"delete kept",True)
                run(next_client,"clear",True,rev=rev)
                run(next_client,"box replacement 1 1 1",True,rev=rev,replace=True)
                assert raw==a.read_bytes()
                run(next_client,"project continue",True,rev="deadbeef")
                assert workspace(next_client,"project continue",rev=rev)[1]["project"]=="confirmed"
                run(next_client,"move kept 1 0 0")
                run(next_client,"done")
            raw=a.read_bytes()
            with mcp(None,env) as (_,next_client):
                assert workspace(next_client)[1]["project"]=="ask"
                assert Path(workspace(next_client,"project new")[1]["scene"])==b
                assert b.read_bytes()==b"" and active()==b
                run(next_client,"box own 1 1 1")
                run(next_client,"done")
            assert b"own" in b.read_bytes() and raw==a.read_bytes()
            run(send,"delete kept",True)
            with subprocess.Popen([BIN,"view"],env=env,cwd=home) as second:
                try:
                    wait_for(lambda:active()==c,"second launch reused a document")
                    assert c.read_bytes()==b""
                    assert Path(workspace(send)[1]["scene"])==c
                    command("xdotool","windowfocus",window)
                    wait_for(lambda:active()==b,"focus did not restore project")
                    assert workspace(send)[1]["project"]=="ask"
                finally:
                    second.kill()
            assert legacy.read_text()=="box existing 1 1 1" and raw==a.read_bytes()
        finally:
            viewer.kill()
        assert viewer.wait(timeout=8)!=0
        wait_for(lambda:active()==projects/"Headless.forge","crashed viewer still active")
    print("Fresh launches, live routing, preconnected pill, confirmation, rejection, switching and cleanup passed")


def check(scene):
    command(BIN, "run", scene, "mat body E74717;box car 3 1 1 .08 :body;require")
    env = {**os.environ, "HOME": str(scene.parent), "XDG_CACHE_HOME": str(scene.parent / "cache"),
           "JOLTCAD_NO_UPDATE": "1"}
    with tempfile.TemporaryFile() as log, subprocess.Popen(
        [BIN, "view", scene], stderr=log, env=env
    ) as viewer:
        try:
            window = command("xdotool", "search", "--sync", "--onlyvisible",
                             "--pid", str(viewer.pid), "--name", "^Window test[.]forge$").splitlines()[0]

            def capture():
                return command("xwd", "-silent", "-id", window)

            def colored(red):
                # Ignore the header and look for a large area of saturated paint.
                pixels = capture()[-(1120 * 800 * 4):]
                b, g, r = (pixels[i::256] for i in range(3))
                count = sum(1 for x, y, z in zip(r, g, b)
                            if (x if red else z) > 2 * max(y, z if red else x))
                return pixels if count > 100 else None

            wait_for(lambda: colored(True), "initial orange scene did not render")
            props = command("xprop", "-id", window, "WM_CLASS", "_GTK_APPLICATION_ID", "_NET_WM_NAME", "_NET_WM_ICON")
            assert b'"joltcad", "JoltCAD"' in props and b"com.iveezor.JoltCAD" in props
            assert b"Window test.forge" in props and b"128 x 128" in props
            command(BIN, "run", scene, "mat body 103AF0")
            wait_for(lambda: colored(False), "live edit did not change the viewport")
            valid = scene.read_bytes()
            time.sleep(.4)
            last = capture()
            scene.write_bytes(b"invalid_op name\n")
            wait_for(lambda: log.tell() > 0, "invalid scene was not reported")
            time.sleep(.4)
            assert capture() == last, "invalid edit replaced the displayed scene"
            scene.write_bytes(valid + b"mat body E74717\n")
            wait_for(lambda: colored(True), "viewport did not recover")

            def press(key):
                command("xdotool", "windowfocus", window, "keydown", key)
                time.sleep(.18)
                command("xdotool", "keyup", key)

            def changed(frame):
                return capture() != frame

            def stable_solid():
                # Wait for the clay frame itself, even if rendering the
                # previous animated frame took longer than a key press.
                if colored(True):
                    return None
                frame = capture()
                time.sleep(.18)
                return frame if capture() == frame else None

            time.sleep(.3)
            original = capture()
            press("1")
            solid = wait_for(stable_solid, "solid mode did not activate")
            assert solid != original
            press("2")
            wait_for(lambda: colored(True), "Studio mode did not restore color")
            wait_for(lambda: changed(original), "Studio lighting is missing")
            press("3")
            wait_for(lambda: capture() == original, "classic mode did not restore original frame")
            command(BIN, "run", scene, "lighting studio 18;particles lit fire 0 -1 0 35")
            wait_for(lambda: changed(original), "effects did not appear")
            time.sleep(.5)
            lit = capture()
            wait_for(lambda: changed(lit), "live particle layer froze")
            press("space")
            time.sleep(.55)
            still = capture()
            time.sleep(.45)
            assert capture() == still, "pause left effects running"
            press("space")
            wait_for(lambda: changed(still), "Space did not resume the scene clock")
            press("1")
            wait_for(lambda: capture() == solid, "expected the original solid frame without FX")
            time.sleep(.4)
            assert capture() == solid, "solid mode still animates"
            press("0")
            wait_for(lambda: changed(solid), "saved Studio mode did not resume")
            press("Home")
            press("1")
            time.sleep(.5)
            before = capture()
            press("p")
            wait_for(lambda: changed(before), "orthographic toggle failed")
            press("Home")
            wait_for(lambda: capture() == before, "Home did not restore perspective")

            def click(x, y):
                command("xdotool", "mousemove", "--window", window, str(x), str(y), "mousedown", "1")
                time.sleep(.2)
                command("xdotool", "mouseup", "1")
                time.sleep(.2)
            click(555, 747)
            wait_for(lambda: changed(before), "AI setup did not open")
            command("xdotool", "mousemove", "--window", window, "610", "470")
            press("Escape")
            wait_for(lambda: capture() == before, "AI setup did not dismiss")
            check_connection(scene, env, capture, click, press, window)
            click(91, 48)
            wait_for(lambda: changed(before), "File menu did not open")
            previous = scene.read_bytes()
            click(136, 219)
            wait_for(lambda: b"R42-1.forge" in command("xdotool", "getwindowname", window), "Title did not follow demo")
            assert scene.read_bytes() == previous
            assert (scene.parent / "JoltCAD/Demos/R42-1.forge").read_bytes() == (ROOT / "examples/racer.forge").read_bytes()
            print("Linux icon and class, title, projection, AI popover and safe File switch passed")
            command("xdotool", "windowfocus", window, "keydown", "Escape")
            assert viewer.wait(timeout=8) == 0
            print("Viewport passed initial render, live edit, invalid edit, recovery, mode changes, live effects and Escape")
        finally:
            if viewer.poll() is None:
                viewer.kill()
            log.seek(0)
            print(log.read().decode(errors="replace").strip())


def check_proof(scene):
    # A synthetic reference detects even a single-pixel shift in the native view.
    w, h = 320, 160
    rgb = bytes((i * 19 + i // 763) % 256 for i in range(w * h * 3))
    raw = b"".join(b"\x00" + rgb[y*w*3:(y+1)*w*3] for y in range(h))

    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))

    png = scene.with_suffix(".png")
    png.write_bytes(b"\x89PNG\r\n\x1a\n"
                    + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
                    + chunk(b"tEXt", b"JoltCAD\x00[0,0,0.5]")
                    + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))
    check = json.loads(command(BIN, "proof", scene, png, "--check"))
    assert check["pixels"] == [w, h] and check["view"] == [0, 0, 0.5]
    assert 0 < check["meanAbsoluteRgbError"] < 255
    with subprocess.Popen([BIN, "proof", scene, png]) as viewer:
        try:
            window = command("xdotool", "search", "--sync", "--onlyvisible",
                             "--pid", str(viewer.pid), "--name", "^JoltCAD").splitlines()[0]

            def capture():
                data = command("xwd", "-silent", "-id", window)[-4*w*h:]
                result = bytearray(len(rgb))
                for n in range(3):
                    result[n::3] = data[2-n::4]
                return bytes(result)

            def press(key):
                command("xdotool", "windowfocus", window, "keydown", key)
                time.sleep(.1)
                command("xdotool", "keyup", key)

            wait_for(lambda: capture() == rgb, "reference pixels changed")
            press("2")
            wait_for(lambda: capture() != rgb, "local view not shown")
            local = capture()
            command("xdotool", "mousemove", "--window", window, str(w//2), str(h//2))
            press("3")
            expected = b"".join(rgb[y*w*3:y*w*3+3*w//2] + local[y*w*3+3*w//2:(y+1)*w*3] for y in range(h))
            wait_for(lambda: capture() == expected, "comparison wipe out of alignment")
            press("1")
            wait_for(lambda: capture() == rgb, "did not restore reference")
            command("xdotool", "windowfocus", window, "keydown", "Escape")
            assert viewer.wait(timeout=8) == 0
            print("Native RGB, camera metadata, comparison wipe and local view passed")
        finally:
            if viewer.poll() is None:
                viewer.kill()


if __name__ == "__main__":
    if sys.argv[1:] != ["--inside-xvfb"]:
        subprocess.run(["xvfb-run", "-a", sys.executable, __file__, "--inside-xvfb"],
                       env={**os.environ, "XMODIFIERS": "@im=none"}, check=True, timeout=100)
        sys.exit(0)
    # Keep pixel comparisons and Escape behavior deterministic across slow CI runs.
    with tempfile.TemporaryDirectory() as data:
        os.environ["XDG_DATA_HOME"] = data
        prefs = Path(data) / "JoltCAD"
        prefs.mkdir()
        (prefs / "hide-github-prompt").touch()
        with tempfile.TemporaryDirectory() as temp:
            check_projects(Path(temp))
        with tempfile.TemporaryDirectory() as temp:
            check(Path(temp) / "Window test.forge")
            check_proof(Path(temp) / "Window test.forge")
