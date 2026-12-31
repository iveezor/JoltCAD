-- Runs the map builder that `ship FOLDER engine=roblox` writes, with Lune's Roblox objects.
--     lune run tests/map_build.luau FOLDER NAME [DUMP.json]
-- The .glb stands in for Studio's importer: one MeshPart for each mesh, in the wrong unit on purpose.
local fs = require("@lune/fs")
local luau = require("@lune/luau")
local process = require("@lune/process")
local roblox = require("@lune/roblox")
local serde = require("@lune/serde")
local folder, name = assert(process.args[1], "Pass the folder"), assert(process.args[2], "Pass the name")
local Instance, CFrame, Vector3 = roblox.Instance, roblox.CFrame, roblox.Vector3

local glb = fs.readFile(`{folder}/{name}.glb`)
local size = string.unpack("<I4", glb, 13)
local doc = serde.decode("json", string.sub(glb, 21, 20 + size))
local game = Instance.new("DataModel")
local workspace = game:GetService("Workspace")
local storage = game:GetService("ServerStorage")
local function import()
	local model = Instance.new("Model")
	model.Name = name
	for _, node in doc.nodes do
		if node.mesh then
			local a = doc.accessors[doc.meshes[node.mesh + 1].primitives[1].attributes.POSITION + 1]
			local part = Instance.new("MeshPart")
			part.Name = node.name
			part.MeshId = node.name
			part.Size = Vector3.new(a.max[1] - a.min[1], a.max[2] - a.min[2], a.max[3] - a.min[3])
			part.Parent = model
			Instance.new("SurfaceAppearance").Parent = part
		end
	end
	model.Parent = workspace
	return model
end
local file = roblox.deserializeModel(fs.readFile(`{folder}/{name}.rbxmx`))
assert(#file == 1 and file[1].ClassName == "ModuleScript" and file[1].Name == name .. "Map")
local module = file[1]
module.Parent = workspace

local history = { commits = 0, cancels = 0 }
function history:TryBeginRecording()
	return "token"
end
function history:FinishRecording(_, op)
	if op == roblox.Enum.FinishRecordingOperation.Commit then
		self.commits += 1
	else
		self.cancels += 1
	end
end
local water = {}
local terrain = {
	FillBlock = function(_, at, block, material)
		assert(block.X > 0 and block.Z > 0)
		table.insert(water, { at = at, size = block, material = material.Name })
	end,
}
local tagged = {}
local services = {
	HttpService = {
		JSONDecode = function(_, s)
			return serde.decode("json", s)
		end,
		JSONEncode = function(_, v)
			return serde.encode("json", v)
		end,
	},
	RunService = {
		IsRunning = function()
			return false
		end,
	},
	CollectionService = {
		AddTag = function(_, item, tag)
			tagged[item] = tag
			item:AddTag(tag)
		end,
		GetTagged = function()
			local list = {}
			for item in tagged do
				table.insert(list, item)
			end
			return list
		end,
	},
	ChangeHistoryService = history,
	ServerStorage = storage,
}
-- Terrain has no engine behind it here.
local place = setmetatable({}, {
	__index = function(_, key)
		if key == "Terrain" then
			return terrain
		end
		local v = workspace[key]
		if type(v) == "function" then
			return function(_, ...)
				return v(workspace, ...)
			end
		end
		return v
	end,
})
local printed = {}
local env = {
	game = {
		GetService = function(_, s)
			return assert(services[s], s)
		end,
	},
	workspace = place,
	script = module,
	print = function(s)
		table.insert(printed, s)
	end,
}
for _, k in { "Instance", "CFrame", "Vector3", "Color3", "Enum" } do
	env[k] = roblox[k]
end
-- The parent of a new thing may be the stand-in for Workspace.
local source = string.gsub(module.Source, "map%.Parent = workspace", "map.Parent = REAL")
source = string.gsub(source, "for _, root in { workspace, Storage }", "for _, root in { REAL, Storage }")
source = string.gsub(source, "top%.Parent ~= workspace", "top.Parent ~= REAL")
env.REAL = workspace
local run = luau.load(source, { debugName = "MapBuild", environment = setmetatable(env, { __index = getfenv() }) })()

-- Nothing changes while the meshes are missing.
local ok, message = pcall(run)
assert(not ok and string.find(tostring(message), "Import " .. name .. ".glb first", 1, true), message)
assert(#workspace:GetChildren() == 1 and history.commits == 0)

import()
local text = run()
print(text)
assert(history.commits == 1 and history.cancels == 0)
local map = assert(workspace:FindFirstChild(name))
assert(map:GetAttribute("JoltCADMap"))
assert(storage:FindFirstChild(name .. "_Kit"), "the meshes are kept")
assert(#workspace:GetChildren() == 2, "the import is tidied away")
local function count(class)
	local n = 0
	for _, i in map:GetDescendants() do
		if i.ClassName == class then
			n += 1
		end
	end
	return n
end
for _, i in map:GetDescendants() do
	if i:IsA("BasePart") then
		assert(i.Anchored, i:GetFullName())
		assert(i.Size.X < 2048 and i.Size.Y < 2048 and i.Size.Z < 2048)
	end
end
local dump = {}
for _, i in map:GetDescendants() do
	if i:IsA("BasePart") then
		table.insert(dump, {
			i.ClassName,
			if i:IsA("MeshPart") then i.MeshId else i.Name,
			i.Transparency,
			i.CanCollide,
			{ i.CFrame:GetComponents() },
			{ i.Size.X, i.Size.Y, i.Size.Z },
			i.Parent.Name,
			i.Name,
		})
	end
end
if process.args[3] then
	fs.writeFile(process.args[3], serde.encode("json", dump))
end
print("parts", #dump, "meshes", count("MeshPart"), "wedges", count("WedgePart"), "blocks", count("Part"), "water", #water)

-- A second export replaces the first and keeps it as a copy.
import()
run()
assert(history.commits == 2 and history.cancels == 0)
assert(storage:FindFirstChild(name .. "_Previous") and #workspace:GetChildren() == 2)
-- And without a new import the kept meshes do.
run()
assert(history.commits == 3 and #workspace:GetChildren() == 2)
print("map builder ok")
