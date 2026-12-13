-- From the repository root, run with lune run tests/preview_motion.luau.
-- Exercise Edit previews and the generated client on the same controlled clock.
local roblox = require("@lune/roblox")
local luau = require("@lune/luau")
local fs = require("@lune/fs")
local Instance, Vector3, Color3 = roblox.Instance, roblox.Vector3, roblox.Color3

local function signal()
    local event = {}
    function event:Connect(callback)
        assert(not self.fire, "Duplicate listener")
        self.fire = callback
        return {Disconnect = function() self.fire = nil end}
    end
    return event
end
for _, name in {"AncestryChanged", "Destroying"} do
    local events = {}
    roblox.implementProperty("Folder", name, function(group)
        events[group] = events[group] or signal()
        return events[group]
    end)
end
local now = 0
local run = {Heartbeat = signal(), IsRunning = function() return false end, IsStudio = function() return true end}
local room = Instance.new("Folder")
local lighting = {
    LightingStyle = roblox.Enum.LightingStyle.Soft,
    GeographicLatitude = 0, ExposureCompensation = -1, EnvironmentDiffuseScale = 0,
    EnvironmentSpecularScale = 0, GlobalShadows = false, ShadowSoftness = 1, Brightness = 1,
    ClockTime = 3, Ambient = Color3.new(), OutdoorAmbient = Color3.new(),
}
local original = table.clone(lighting)
local services = {Lighting = lighting, RunService = run}
local env = table.clone(roblox)
env.game = {GetService = function(_, name) return services[name] end}
env.workspace = room
env.os = {clock = function() return now end}
local motion = fs.readFile("scripts/StudioMotion.luau")
local effects = motion .. "\nlocal joltMotionSource = [==[\n" .. motion .. "\n]==]\n" .. fs.readFile("scripts/StudioEffects.luau")
local apply, seek = luau.load(effects .. "\nreturn applyJoltEffects, poseJoltEffects",
    {environment = env, injectGlobals = true})()
local scene, wall = Instance.new("Model"), Instance.new("MeshPart")
wall.Name = "wall"
wall.Parent = scene
wall.CFrame = roblox.CFrame.identity
wall.Size = Vector3.new(6, 2, 1)
local anchor = {name="wall", size={6,2,1}, frame={0,0,0, 1,0,0, 0,1,0, 0,0,1}}
local sheet = {cols=4, rows=2, fps=10, file="plate.png"}
local arc = {kind="beam", name="arc", from={0,1,0}, to={0,5,0}, width=0.125,
    end_width=0, bend=-1, speed=1, color={0,200,250}, end_color={255,50,180}, opacity=0.7}
local ring = {kind="wave", name="ring", position={0,0,0}, radius=4, width=1,
    duration=0.5, period=1, delay=0.125, color={255,215,60}, opacity=0.8}
local data = {
    schema="joltcad.effects.v1", unit="stud", anchor=anchor,
    assets={{file="plate.png", png="Effect001.png", width=3072, height=640, id="123"}},
    lighting={enabled=true, clock=16, ambient={32,64,100}, brightness=3},
    items={
        arc, ring,
        {kind="hologram", name="crystal", position={0,2,1}, width=3, height=4, sheet=sheet, color={0,200,250}},
        {kind="panel", name="sign", host=anchor, opacity=1, sheet=sheet,
            surface={width=6, height=2, frame={0,0,0.5, 1,0,0, 0,1,0, 0,0,1}}},
    },
}
local options = {temporary={["Effect001.png"]="rbxtemp://local"}, recording=false}
local moving = apply(scene, data, options)
assert(not moving:FindFirstChild("JoltCADMotion") and not run.Heartbeat.fire)
assert(moving.sign.Panel.CanvasSize == roblox.Vector2.new(768,320))
local function verify(group, seconds)
    local frame = math.floor(seconds * 10) % 8
    local holo = group.Origin.crystal.Hologram
    for _, gui in {group.sign.Panel, holo} do
        local label = gui.Crop.Art
        assert(label.Position.X.Scale == -(frame % 4))
        assert(label.Position.Y.Scale == -math.floor(frame / 4))
        assert(label.Size.X.Scale == 4 and label.Size.Y.Scale == 2)
    end
    assert(math.abs(holo.StudsOffsetWorldSpace.Y - math.sin(seconds * 1.1 * math.pi) * 0.22) < 1e-5)
    assert(math.abs(holo.Crop.Scan.Position.Y.Scale - (seconds * 0.6 % 1) * 0.982) < 1e-5)
    local strip = group.Origin.arc.Beam
    assert(strip.CurveSize0 == 0 and strip.Width1 == 0)
    assert(strip.Attachment0.CFrame.XVector.Magnitude == 1)
    local phase = math.floor((seconds % 1) * 64 + 0.5) / 64
    local pulse = (0.5 + 0.5 * math.cos((0.25 - phase) * math.pi * 2)) ^ 8
    assert(math.abs(strip.Transparency.Keypoints[5].Value - (1 - arc.opacity * (0.62 + 0.38*pulse))) < 1e-5)
    local quarter = group.Origin.ring.Arc1
    local f = (seconds - ring.delay) % ring.period / ring.duration
    assert(quarter.Enabled == (seconds > ring.delay and f > 0 and f < 1))
    if quarter.Enabled then
        local alpha = ring.opacity * math.min(f / 0.045, 1) * (1 - f)^1.5
        assert(math.abs(quarter.Transparency.Keypoints[1].Value - (1 - alpha)) < 1e-5)
        local outer = quarter.Attachment0.CFrame.Position.X + quarter.Width0 * 0.5
        assert(math.abs(outer - (ring.radius * (1 - (1 - f)^2) + ring.width * (1 - 0.65*f) * 0.5)) < 1e-5)
    end
end
scene.Parent = room
moving.AncestryChanged.fire()
moving.AncestryChanged.fire()
now = 0.45
run.Heartbeat.fire()
verify(moving, now)
scene.Parent = nil
moving.AncestryChanged.fire()
assert(not run.Heartbeat.fire)
scene.Parent = room
moving.AncestryChanged.fire()
now += 0.25
run.Heartbeat.fire()
verify(moving, 0.25)
moving.Destroying.fire()
assert(not run.Heartbeat.fire)

-- A timed request never starts an Edit loop, even in Workspace.
options.previewTime = 0.7
local frozen = apply(scene, data, options)
assert(not run.Heartbeat.fire and not frozen:FindFirstChild("JoltCADMotion"))
verify(frozen, Vector3.new(0.7,0,0).X)
assert(frozen.sign.Panel.Crop.Art.Image == "rbxtemp://local")
for k,v in original do assert(lighting[k] == v) end
options.previewTime = -1
assert(not pcall(apply, scene, data, options) and frozen.Parent == scene)

-- A setter failure must restore all earlier settings and the original effects.
local attempts, refused = 0, nil
services.Lighting = setmetatable({}, {
    __index = lighting,
    __newindex = function(_, k, v)
        attempts += 1
        if attempts == 7 then refused = k end
        assert(refused ~= k, "Read-only property")
        lighting[k] = v
    end,
})
local persistent = {lighting=true, recording=false}
assert(not pcall(apply, scene, data, persistent) and frozen.Parent == scene and refused)
for k,v in original do assert(lighting[k] == v) end
services.Lighting = lighting
local saved = apply(scene, data, persistent)
assert(lighting.GeographicLatitude == 41.733333 and lighting.GlobalShadows)
assert(lighting.EnvironmentDiffuseScale == 1 and lighting.EnvironmentSpecularScale == 1)
assert(lighting.LightingStyle == roblox.Enum.LightingStyle.Realistic)
assert(lighting.ShadowSoftness == 0.2 and lighting.ExposureCompensation == 0)
assert(lighting.ClockTime == 16 and lighting.Brightness == 3)
assert(lighting.Ambient == Color3.fromRGB(32,64,100) and lighting.Ambient == lighting.OutdoorAmbient)

-- The detached copy lets us compare editor scrubbing with live client poses.
env.workspace = {GetServerTimeNow = function() return now end}
env.script = {Destroying = signal(), Parent = {
    DescendantAdded = signal(), DescendantRemoving = signal(),
    GetDescendants = function() return saved:GetDescendants() end,
}}
now = 0
luau.load(saved.JoltCADMotion.Source, {environment = env, injectGlobals = true})()
for _, seconds in {0, 0.125, 0.126, 0.25, 0.3, 0.4, 0.625, 0.7, 0.75, 0.8, 1.2, 5/3, 4, 32.05} do
    now = Vector3.new(seconds,0,0).X
    seek(frozen, seconds)
    run.Heartbeat.fire()
    verify(frozen, now)
    verify(saved, now)
end
env.script.Destroying.fire()
assert(not run.Heartbeat.fire)
-- A steady ribbon needs no client script, uploaded texture or event listener.
data.assets, data.items = {}, {arc}
arc.speed = 0
local steady = apply(scene, data, {recording=false})
assert(not steady:FindFirstChild("JoltCADMotion") and not run.Heartbeat.fire)
assert(math.abs(steady.Origin.arc.Beam.Transparency.Keypoints[1].Value - 0.3) < 1e-5)

-- Reject tampered sidecars while preserving the previous generated folder.
local function reject(items)
    data.items = items
    assert(not pcall(apply, scene, data, {recording=false}))
    assert(steady.Parent == scene and not run.Heartbeat.fire)
end
for key, value in {width=0,end_width=-1,bend=1001,speed=11,opacity=2,to=arc.from,end_color={1,2,256}} do
    local bad = table.clone(arc)
    bad[key] = value
    reject({bad})
end
for key, value in {radius=0,width=5,delay=-1,period=0.2,duration=0,opacity=-1} do
    local bad = table.clone(ring)
    bad[key] = value
    reject({bad})
end
reject(table.create(33, arc))
reject(table.create(17, ring))

-- Single-shot animation must shut down its Heartbeat even when the rest of
-- the model stays alive. Epoch-sized server time must not skip the effect.
data.items = {ring}
ring.period = 0
local once = apply(scene, data, {recording=false})
env.script.Destroying = signal()
env.script.Parent.GetDescendants = function() return once:GetDescendants() end
now = 1700000000
luau.load(once.JoltCADMotion.Source, {environment = env, injectGlobals = true})()
now += 0.25
run.Heartbeat.fire()
assert(once.Origin.ring.Arc1.Enabled)
now += 0.375
run.Heartbeat.fire()
assert(not once.Origin.ring.Arc1.Enabled and not run.Heartbeat.fire)
env.script.Destroying.fire()
env.workspace = room
local editOnce = apply(scene, data, {recording=false, temporary={}})
editOnce.AncestryChanged.fire()
now += 0.25
run.Heartbeat.fire()
assert(editOnce.Origin.ring.Arc1.Enabled)
now += 1
run.Heartbeat.fire()
assert(not editOnce.Origin.ring.Arc1.Enabled and not run.Heartbeat.fire)
print("Verified Edit and Play motion, beams, waves, teardown, lighting, limits and rollback")
