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
local apply, seek = luau.load(fs.readFile("scripts/StudioEffects.luau") .. "\nreturn applyJoltEffects, poseJoltEffects",
    {environment = env, injectGlobals = true})()
local scene, wall = Instance.new("Model"), Instance.new("MeshPart")
wall.Name = "wall"
wall.Parent = scene
wall.CFrame = roblox.CFrame.identity
wall.Size = Vector3.new(6, 2, 1)
local anchor = {name="wall", size={6,2,1}, frame={0,0,0, 1,0,0, 0,1,0, 0,0,1}}
local sheet = {cols=4, rows=2, fps=10, file="plate.png"}
local data = {
    schema="joltcad.effects.v1", unit="stud", anchor=anchor,
    assets={{file="plate.png", png="Effect001.png", width=3072, height=640, id="123"}},
    lighting={enabled=true, clock=16, ambient={32,64,100}, brightness=3},
    items={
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
luau.load(saved.JoltCADMotion.Source, {environment = env, injectGlobals = true})()
for _, seconds in {0, 0.125, 0.3, 0.4, 0.7, 0.75, 0.8, 1.2, 5/3, 4, 32.05} do
    now = Vector3.new(seconds,0,0).X
    seek(frozen, seconds)
    run.Heartbeat.fire()
    verify(frozen, now)
    verify(saved, now)
end
env.script.Destroying.fire()
assert(not run.Heartbeat.fire)
print("Verified Edit motion, timed poses, Play client, teardown, lighting profile and rollback")
