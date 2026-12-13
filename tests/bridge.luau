-- Run with Lune and the exported Rust fixture from tests/bridge.rs.
-- Uses Lune's Roblox objects and math. The editor services and clock are test doubles.
local fs = require("@lune/fs")
local luau = require("@lune/luau")
local process = require("@lune/process")
local roblox = require("@lune/roblox")
local serde = require("@lune/serde")
local folder = assert(process.args[1], "Pass the JOLTCAD_BRIDGE_FIXTURE directory")
local data = serde.decode("json", fs.readFile(folder .. "/Effects.json"))
local Instance, CFrame, Vector3 = roblox.Instance, roblox.CFrame, roblox.Vector3
local scene = Instance.new("Model")
local wall = Instance.new("MeshPart")
wall.Name = "wall"
wall.Parent = scene
wall.Size = Vector3.new(4, 6, 2)
local transform = CFrame.new(71, 6, -15) * CFrame.Angles(0, math.pi / 2, 0)
wall.CFrame = transform * CFrame.new(10, 30, -20)

local history = { commits = 0, cancels = 0 }
function history:TryBeginRecording()
    assert(not self.active)
    self.active = "test"
    return self.active
end
function history:FinishRecording(token, op)
    assert(token == self.active)
    if op == roblox.Enum.FinishRecordingOperation.Commit then
        self.commits += 1
    else
        assert(op == roblox.Enum.FinishRecordingOperation.Cancel)
        self.cancels += 1
    end
    self.active = nil
end
local services = {
    RunService = { IsStudio = function() return true end, IsRunning = function() return false end },
    Selection = { Get = function() return { scene } end },
    HttpService = { JSONDecode = function(_, s) return serde.decode("json", s) end },
    Lighting = { ClockTime = 12, GlobalShadows = false, Brightness = 1 },
    ChangeHistoryService = history,
}
local game = { GetService = function(_, name) return assert(services[name], name) end }
local function execute(source, globals)
    local env = table.clone(roblox)
    env.game = game
    for key, value in globals or {} do env[key] = value end
    return luau.load(source, { environment = env, injectGlobals = true })()
end
local function near(actual, expected)
    assert((actual - expected).Magnitude < 0.0001, tostring(actual) .. " expected " .. tostring(expected))
end

local command = fs.readFile(folder .. "/ApplyEffects.luau")
execute(command)
assert(history.commits == 1 and services.Lighting.ClockTime == 12)
local group = scene.JoltCADEffects
local origin = group.Origin
assert(origin:FindFirstChild("holo").Hologram.Crop.Art.Image == "rbxassetid://9007199254740991")
assert(group.sign.Panel.Face == roblox.Enum.NormalId.Back)
near(group.sign.Size, Vector3.new(4, 6, 0.02))
near(group.sign.CFrame.Position, (wall.CFrame * CFrame.new(0, 0, 0.994)).Position)
near((origin.CFrame * origin.holo.CFrame).Position, (transform * CFrame.new(0, 2, -1)).Position)
near((origin.CFrame * origin.bulb.CFrame).Position, (transform * CFrame.new(1, 3, -2)).Position)
assert(origin.bulb.Light.Range == 10 and origin.fire.fire.Rate == 28)
assert(origin.smoke.smoke.Texture == "rbxasset://textures/particles/smoke_main.dds")
assert(origin.sparks.sparks.Texture == "rbxassetid://9007199254740991")
assert(group.JoltCADMotion.RunContext == roblox.Enum.RunContext.Client)

-- Evaluate the native cubic in the rotated, translated host frame. Its
-- midpoint must retain the requested quadratic bend and both endpoint widths.
local beam = origin.tube.Beam
assert(beam:IsA("Beam") and beam.FaceCamera and beam.Texture == "")
assert(beam.Width0 == 1 and beam.Width1 == 0.5 and beam.Segments >= 16)
assert(beam.Color.Keypoints[1].Value == roblox.Color3.fromRGB(204,85,0))
assert(beam.Color.Keypoints[2].Value == roblox.Color3.fromRGB(17,102,255))
assert(origin.tube.Halo.Width0 == 2.5 and origin.tube.Core.Width0 < beam.Width0)
local start = origin.CFrame * beam.Attachment0.CFrame
local finish = origin.CFrame * beam.Attachment1.CFrame
local p1 = start.Position + start.XVector * beam.CurveSize0
local p2 = finish.Position - finish.XVector * beam.CurveSize1
near(start.Position, transform * Vector3.new(1,3,-2))
near(finish.Position, transform * Vector3.new(5,3,-2))
near((start.Position + 3*p1 + 3*p2 + finish.Position) / 8, transform * Vector3.new(3,5,-2))
local ring = origin.tide
assert(#ring:GetChildren() == 4 and not ring.Arc1.Enabled)
for i=1,4 do
    local arc = ring["Arc"..i]
    assert(not arc.FaceCamera and arc.Texture == "")
    assert(arc.Attachment1 == ring["Arc"..(i % 4 + 1)].Attachment0)
end

-- Drive the actual generated client source at deterministic times.
local function signal()
    local s = {}
    function s:Connect(fn)
        s.fn = fn
        return { Disconnect = function() s.fn = nil end }
    end
    return s
end
local heartbeat, destroy, added, removed = signal(), signal(), signal(), signal()
services.RunService.Heartbeat = heartbeat
local time = 0.39
execute(group.JoltCADMotion.Source, {
    workspace = { GetServerTimeNow = function() return time end },
    script = {
        Parent = {
            DescendantAdded = added,
            DescendantRemoving = removed,
            GetDescendants = function() return group:GetDescendants() end,
        },
        Destroying = destroy,
    },
})
heartbeat.fn()
local label = group.sign.Panel.Crop.Art
local holo = origin.holo.Hologram
assert(label.Position.X.Scale == -1 and label.Position.Y.Scale == -1)
assert(holo.StudsOffsetWorldSpace.Y > 0 and holo.Crop.Scan.Position.Y.Scale > 0)
removed.fn(label)
time = 0.5
heartbeat.fn()
assert(label.Position.Y.Scale == -1)
added.fn(label)
heartbeat.fn()
assert(label.Position.X.Scale == 0 and label.Position.Y.Scale == 0)
time = 0.39 + 0.625
heartbeat.fn()
-- Negative speed travels toward the first attachment, here at phase 0.75.
assert(math.abs(beam.Transparency.Keypoints[13].Value - 0.2) < 1e-5)
assert(math.abs(beam.Transparency.Keypoints[5].Value - (1 - 0.8*0.62)) < 1e-5)
local arc = ring.Arc1
assert(arc.Enabled and math.abs(arc.Width0 - 0.3375) < 1e-5)
assert(math.abs(arc.CurveSize1 - 3.75*0.55228475) < 1e-5)
near((origin.CFrame * arc.Attachment0.CFrame).Position, transform * Vector3.new(6.75,1,-2))
near((origin.CFrame * arc.Attachment1.CFrame).Position, transform * Vector3.new(3,1,1.75))
time += 0.75
heartbeat.fn()
assert(not arc.Enabled)
time += 1.25
heartbeat.fn()
assert(arc.Enabled)
destroy.fn()
assert(not heartbeat.fn and not added.fn and not removed.fn)

local apply = execute(command:split("local selected = game:GetService")[1] .. "\nreturn applyJoltEffects")
local function reject(why, options)
    local ok, err = pcall(apply, scene, data, options)
    assert(not ok and string.find(tostring(err), why, 1, true), tostring(err))
    assert(scene.JoltCADEffects == group and not history.active)
end
wall.Size = Vector3.new(4, 1, 2)
reject("Size mismatch")
wall.Size = Vector3.new(4, 6, 2)
local copy = wall:Clone()
copy.Parent = scene
reject("duplicate")
copy:Destroy()
local handmade = Instance.new("Folder")
handmade.Parent = group
reject("custom children")
handmade:Destroy()
data.assets[1].id = ""
reject("Map Roblox image IDs")
reject("Invalid image asset ID", { assets = { ["parcel.png"] = "invalid" } })
local options = { assets = { ["Effect001.png"] = "111" }, lighting = true }
data.lighting.brightness = -1
reject("Invalid effects number", options)
assert(services.Lighting.ClockTime == 12 and not services.Lighting.GlobalShadows and history.cancels == 1)
data.lighting.brightness = 2.4
local fresh = apply(scene, data, options)
assert(#scene:GetChildren() == 2 and not group.Parent and fresh.Parent == scene)
assert(fresh.sign.Panel.Crop.Art.Image == "rbxassetid://111")
assert(history.commits == 2 and services.Lighting.ClockTime == 17 and services.Lighting.GlobalShadows)
data.assets[1].id = "222"
local preview = apply(scene, data, {
    temporary = { ["Effect001.png"] = "rbxtemp://local" }, animate = false, recording = false,
})
assert(not preview:FindFirstChild("JoltCADMotion") and history.commits == 2)
assert(preview.sign.Panel.Crop.Art.Image == "rbxtemp://local")
print("Bridge verified native classes, transformed positions, motion, image mapping, rollback and replacement")
