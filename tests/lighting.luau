-- Detached consumer of the actual Studio output. Run after the Rust lighting
-- suite with lune run tests/lighting.luau "$JOLTCAD_LIGHTING_FIXTURE".
local fs = require("@lune/fs")
local luau = require("@lune/luau")
local process = require("@lune/process")
local roblox = require("@lune/roblox")
local serde = require("@lune/serde")
local folder = assert(process.args[1] or process.env.JOLTCAD_LIGHTING_FIXTURE, "Provide the lighting fixture directory")
local function read(name)
    return fs.readFile(folder .. "/" .. name)
end

local Instance, CFrame, Vector3 = roblox.Instance, roblox.CFrame, roblox.Vector3
local scene = Instance.new("Model")
local data = serde.decode("json", read("Effects.json"))
local samples = serde.decode("json", read("samples.json"))
local paths = serde.decode("json", read("paths.json"))
local stage = CFrame.new(15, 6, -8) * CFrame.Angles(0.15, 0.84, -0.5)
local function host(h)
    if scene:FindFirstChild(h.name) then return end
    local part = Instance.new("MeshPart")
    part.Name = h.name
    part.Size = Vector3.new(table.unpack(h.size))
    part.CFrame = stage * CFrame.new(table.unpack(h.frame))
    part.Parent = scene
end
host(data.anchor)
for _, item in data.items do host(item.follow.host) end
local bone = Instance.new("Bone")
bone.Name = "Grip"
bone.Parent = scene.blade
local boneWorld = stage

local function signal()
    local s = {}
    function s:Connect(callback)
        assert(not s.fire, "Duplicate connection")
        s.fire = callback
        return { Disconnect = function() s.fire = nil end }
    end
    return s
end
local heartbeat, added, removed, destroy = signal(), signal(), signal(), signal()
local commits = 0
local services = {
    RunService = {
        Heartbeat = heartbeat, IsStudio = function() return true end, IsRunning = function() return false end,
    },
    HttpService = { JSONDecode = function(_, text) return serde.decode("json", text) end },
    Selection = { Get = function() return { scene } end },
    Lighting = {},
    ChangeHistoryService = {
        TryBeginRecording = function() return "fx" end,
        FinishRecording = function(_, token, op)
            assert(token == "fx" and op == roblox.Enum.FinishRecordingOperation.Commit)
            commits += 1
        end,
    },
}
local function execute(source, globals)
    local env = table.clone(roblox)
    env.game = { GetService = function(_, key) return assert(services[key], key) end }
    for key, val in globals or {} do env[key] = val end
    return luau.load(source, { environment = env, injectGlobals = true })()
end
local command = read("ApplyEffects.luau")
execute(command)
local group = scene.JoltCADEffects
local grip = group["Origin.blade"]
local handle = group["Origin.handle"]
assert(grip.Follow.Part0 == scene.blade and handle.Follow.Part0 == scene.handle)
assert(not group:FindFirstChild("omitted", true))
assert(grip.lamp.JoltBone.Value == bone)
local function world(attachment)
    return (attachment.Parent.CFrame * attachment.CFrame).Position
end
local function near(actual, expected)
    local error = (actual - expected).Magnitude
    assert(error < 0.0002, tostring(actual) .. " expected " .. tostring(expected))
    return error
end
local function meters(position)
    return stage * (Vector3.new(position[1], position[3], -position[2]) / 0.28)
end
near(world(handle["local"]), meters(samples[1]["local"].position))

-- Drive the emitted Client Script using a deterministic clock. Lune supplies
-- real Roblox values. Editor services and the animator's bone pose are doubles.
local seconds = 0
execute(group.JoltCADMotion.Source, {
    workspace = { GetServerTimeNow = function() return seconds end },
    script = {
        Parent = {
            DescendantAdded = added, DescendantRemoving = removed,
            GetDescendants = function() return group:GetDescendants() end,
        },
        Destroying = destroy,
    },
})
local maximum, pathError = 0, 0
assert(#samples == 48)
for i, reference in samples do
    seconds = (i - 1) / 48
    boneWorld = stage * CFrame.new(seconds / 0.28, 0, 0) * CFrame.Angles(0, 0, -seconds * math.pi / 2)
    bone.TransformedWorldCFrame = boneWorld
    heartbeat.fire()
    local tip = meters(reference.lamp.position)
    maximum = math.max(maximum, near(world(grip.lamp), tip))
    near(world(grip.sparks), tip)
    local branches = paths[i].branches
    assert(#branches == 4)
    for branch, row in branches do
        for k, knot in row do
            local point = grip["arc." .. branch .. "." .. k]
            pathError = math.max(pathError, near(world(point), meters(knot.point)))
            if k > 1 then
                local segment = grip.arc["Beam." .. branch .. "." .. (k - 1)]
                assert(segment.Attachment1 == point and segment.Segments == 1)
                assert(math.abs(segment.Width0 - row[k-1].width / 0.28) < 0.00001)
                assert(math.abs(segment.Width1 - knot.width / 0.28) < 0.00001)
            end
        end
    end
    assert((world(grip.lamp) - world(grip["arc.1.1"])).Magnitude < 1e-6)
    near(world(grip["arc.Spill"]), meters(branches[1][9].point))
    assert((world(grip["arc.Spill"]) - world(grip["arc.1.9"])).Magnitude < 1e-6)
    assert(math.abs(grip.lamp.Light.Brightness - reference.lamp.brightness) < 0.000025)
    assert(math.abs(grip["arc.Spill"].Light.Brightness - 0.4 * reference.arc.gain) < 0.000025)
    local phase = 1 / 32 - seconds * 2
    local band = 0.62 + 0.38 * (0.5 + 0.5 * math.cos(phase * 2 * math.pi)) ^ 8
    assert(math.abs(grip.arc["Beam.1.1"].Brightness - 2 * reference.arc.gain * band) < 0.000025)
    assert(math.abs(grip.sparks.sparks.Brightness - reference.sparks.gain) < 0.000025)
end
destroy.fire()
assert(not heartbeat.fire and not added.fire and not removed.fire)

-- Missing or ambiguous targets fail before replacing an existing good folder.
local function rejects(text, reason)
    local ok, err = pcall(execute, text)
    assert(not ok and string.find(tostring(err), reason, 1, true), tostring(err))
    assert(scene.JoltCADEffects == group and commits == 1)
end
bone.Parent = nil
rejects(command, "Missing or ambiguous bone Grip")
bone.Parent = scene.blade
local duplicate = bone:Clone()
duplicate.Parent = scene.blade
rejects(command, "Ambiguous effect bone Grip")
duplicate:Destroy()
scene.handle.Name = "missing"
rejects(command, "Missing or duplicate MeshPart handle")
scene.missing.Name = "handle"
services.HttpService.JSONDecode = function(_, text)
    local decoded = serde.decode("json", text)
    decoded.items[1].pulse.period = 0.001
    return decoded
end
rejects(command, "Invalid impact timing")
print("STUDIO_OK 48 frames, max lamp error in studs", maximum, "max path error", pathError, "pulse, spill and rollback verified")
