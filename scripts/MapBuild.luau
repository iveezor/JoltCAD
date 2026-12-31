-- Sets up a map made with JoltCAD. In Studio, after importing the .glb next to this file:
--     require(workspace.NAMEMap)()
-- It places every copy of the imported meshes, builds what players stand on and bump into,
-- a hidden spawn, invisible walls around the map, water and lamps. Undo takes it all back.
-- Run it again after a new import: the old map moves to ServerStorage as NAME_Previous.
local Http = game:GetService("HttpService")
local Storage = game:GetService("ServerStorage")
local Tags = game:GetService("CollectionService")

local function read(from)
	local parts = from:GetChildren()
	table.sort(parts, function(a, b)
		return tonumber(a.Name) < tonumber(b.Name)
	end)
	local text = {}
	for _, part in parts do
		table.insert(text, part.Value)
	end
	return Http:JSONDecode(table.concat(text))
end

local function vector(n, at)
	at = at or 1
	return Vector3.new(n[at], n[at + 1], n[at + 2])
end

-- Place, turn, then one scale for all sides or three.
local function frame(n)
	local cf = CFrame.new(n[1], n[2], n[3], n[4], n[5], n[6], n[7])
	local scale = Vector3.new(1, 1, 1)
	if n[10] then
		scale = vector(n, 8)
	elseif n[8] then
		scale = Vector3.new(n[8], n[8], n[8])
	end
	return cf, scale
end

local function new(class, name, parent)
	local i = Instance.new(class)
	i.Name = name
	i.Parent = parent
	return i
end

-- A part that nobody sees.
local function ghost(part)
	part.Anchored = true
	part.CanTouch = false
	part.CastShadow = false
	part.TopSurface = Enum.SurfaceType.Smooth
	part.BottomSurface = Enum.SurfaceType.Smooth
	return part
end

-- Some properties are missing in older versions of Studio.
local function try(item, key, value)
	pcall(function()
		item[key] = value
	end)
end

-- The imported meshes by name, newest place first.
local function find(names, skip)
	local found, count = {}, 0
	for _, root in { workspace, Storage } do
		for _, part in root:GetDescendants() do
			if part:IsA("MeshPart") then
				for _, name in { part.Name, (string.gsub(part.Name, "_Node$", "")), part.Parent.Name } do
					if names[name] and not found[name] and not (skip and part:IsDescendantOf(skip)) then
						found[name] = part
						count += 1
						break
					end
				end
			end
		end
	end
	return found, count
end

-- One finished mesh to copy from.
local function prepare(item, mesh)
	local part = mesh:Clone()
	for _, child in part:GetChildren() do
		if not child:IsA("SurfaceAppearance") then
			child:Destroy()
		end
	end
	part.Size = vector(item.s)
	part.PivotOffset = CFrame.new()
	part.Anchored = true
	part.CanTouch = false
	part.CanCollide = item.k ~= nil
	part.CanQuery = item.k ~= nil
	try(part, "CollisionFidelity", Enum.CollisionFidelity[item.k or "Box"])
	if item.small then
		part.CastShadow = false
	end
	if item.color then
		part.Color = Color3.fromHex(item.color)
	end
	local skin = part:FindFirstChildOfClass("SurfaceAppearance")
	if item.cut then
		try(part, "DoubleSided", true)
		if skin then
			try(skin, "AlphaMode", Enum.AlphaMode.Transparency)
		end
	elseif item.glow then
		if skin then
			skin:Destroy()
		end
		part.Material = Enum.Material.Neon
		part.Color = Color3.fromHex(item.glow)
		part.CastShadow = false
	elseif item.glass then
		part.Material = Enum.Material.Glass
		part.Transparency = item.glass[2]
		if item.color and skin then
			skin:Destroy()
		end
		part.CastShadow = false
	end
	return part
end

-- A slab under one triangle: two wedges, back to back along its longest side.
local THICK = 1.5
local function slab(a, b, c, color, material, parent)
	local ab, ac, bc = b - a, c - a, c - b
	local x, y, z = ab:Dot(ab), ac:Dot(ac), bc:Dot(bc)
	if x > y and x > z then
		c, a = a, c
	elseif y > z and y > x then
		a, b = b, a
	end
	ab, ac, bc = b - a, c - a, c - b
	local flat = ac:Cross(ab)
	if flat.Magnitude < 1e-4 then
		return 0
	end
	local right = flat.Unit
	local up = bc:Cross(right).Unit
	local back = bc.Unit
	local tall = math.abs(ab:Dot(up))
	local down = if right.Y > 0 then -right else right
	local count = 0
	for _, side in { { b, ab, right, back }, { c, ac, -right, -back } } do
		local long = math.abs(side[2]:Dot(back))
		if long > 0.02 then
			local w = ghost(Instance.new("WedgePart"))
			w.Name = "Floor"
			w.Size = Vector3.new(THICK, tall, long)
			w.CFrame = CFrame.fromMatrix((a + side[1]) / 2 + down * (THICK / 2), side[3], up, side[4])
			w.Color = color
			w.Material = material
			w.Parent = parent
			count += 1
		end
	end
	return count
end

local function build(data, map, found)
	local told = { things = 0, blocks = 0, floor = 0, lamps = 0 }
	local ground = new("Folder", "Ground", map)
	for _, item in data.ground do
		local part = prepare(item, found[item.n])
		part.Name = "Ground"
		part.CFrame = CFrame.new(vector(item.c))
		try(part, "RenderFidelity", Enum.RenderFidelity.Precise)
		part.Parent = ground
	end
	local floors = new("Folder", "Floor", map)
	for _, floor in data.floors do
		local points = floor.points
		local colors = {}
		for i, c in floor.colors do
			colors[i] = { Color3.fromHex(c[1]), Enum.Material[c[2]] }
		end
		for i = 1, #floor.faces, 4 do
			local f = floor.faces
			local tone = colors[f[i + 3] + 1]
			told.floor += slab(
				vector(points, f[i] * 3 + 1),
				vector(points, f[i + 1] * 3 + 1),
				vector(points, f[i + 2] * 3 + 1),
				tone[1],
				tone[2],
				floors
			)
		end
	end
	for _, kit in data.kits do
		local ready = {}
		for i, item in kit.p do
			ready[i] = prepare(item, found[item.n])
		end
		local loose = #kit.p == 1 and not kit.b and not kit.l and not kit.hinge
		for _, place in kit.at do
			local cf, scale = frame(place[2])
			local set = string.match(place[1], "^(.*)%.%d+$") or place[1]
			local parent = map:FindFirstChild(set)
			if #kit.at > 1 or loose then
				parent = parent or new("Folder", set, map)
			else
				parent = map
			end
			local model = parent
			if not loose then
				model = Instance.new("Model")
				model.Name = place[1]
			end
			local door
			if kit.hinge then
				door = new("Model", "Door", model)
			end
			local lamp
			for i, item in kit.p do
				local part = ready[i]:Clone()
				local center = vector(item.c) * scale
				part.Size = vector(item.s) * scale
				part.CFrame = cf * CFrame.new(center)
				if loose then
					part.Name = place[1]
					part.PivotOffset = CFrame.new(-center)
				else
					part.Name = if item.glow then "Glow" else "Mesh"
				end
				part.Parent = if item.door then door else model
				if item.glow and not lamp then
					lamp = part
				end
			end
			for _, block in kit.b or {} do
				local n = block[2]
				local part = ghost(Instance.new("Part"))
				local turn = if n[7] then CFrame.new(0, 0, 0, n[7], n[8], n[9], n[10]) else CFrame.new()
				part.Name = "Collision"
				-- A turned block keeps its shape only under an even scale.
				part.Size = vector(n, 4) * (if n[7] then Vector3.new(scale.X, scale.X, scale.X) else scale)
				part.CFrame = cf * CFrame.new(vector(n) * scale) * turn
				if block[1] == 1 then
					-- Inside of a wall: cameras stop at it, nobody sees it.
					part.Color = Color3.fromHex(kit.tone)
				else
					part.Transparency = 1
				end
				part.Parent = model
				told.blocks += 1
			end
			for _, light in kit.l or {} do
				if lamp then
					local at = new("Attachment", "Lamp", lamp)
					at.CFrame = lamp.CFrame:Inverse() * cf * CFrame.new(vector(light[1]) * scale)
					local l = new("PointLight", "Light", at)
					l.Color = Color3.fromHex(light[2])
					l.Range = 16 * scale.X
					l.Brightness = 1
					told.lamps += 1
				end
			end
			if door then
				door.WorldPivot = cf * CFrame.new(vector(kit.hinge[1]) * scale)
				door:SetAttribute("Swing", kit.hinge[2])
				Tags:AddTag(door, "JoltCADDoor")
			end
			if not loose then
				model.WorldPivot = cf
				model.Parent = parent
			end
			told.things += 1
		end
		for _, part in ready do
			part:Destroy()
		end
	end
	local e = data.edge
	if e then
		local walls = new("Folder", "Edge", map)
		local lo, hi = Vector3.new(e[1], e[2] - 40, e[3]), Vector3.new(e[4], e[5] + 60, e[6])
		local mid, size = (lo + hi) / 2, hi - lo
		for _, w in {
			{ Vector3.new(lo.X, mid.Y, mid.Z), Vector3.new(4, size.Y, size.Z) },
			{ Vector3.new(hi.X, mid.Y, mid.Z), Vector3.new(4, size.Y, size.Z) },
			{ Vector3.new(mid.X, mid.Y, lo.Z), Vector3.new(size.X, size.Y, 4) },
			{ Vector3.new(mid.X, mid.Y, hi.Z), Vector3.new(size.X, size.Y, 4) },
		} do
			local part = ghost(Instance.new("Part"))
			part.Name = "Wall"
			part.Size = w[2]
			part.CFrame = CFrame.new(w[1])
			part.Transparency = 1
			part.CanQuery = false
			part.Parent = walls
		end
	end
	if data.spawn then
		local at, way = vector(data.spawn[1]), vector(data.spawn[2])
		local s = Instance.new("SpawnLocation")
		ghost(s)
		s.Name = "Spawn"
		s.Size = Vector3.new(8, 1, 8)
		s.CFrame = CFrame.lookAt(at + Vector3.new(0, 1, 0), at + way + Vector3.new(0, 1, 0))
		s.Transparency = 1
		s.CanCollide = false
		s.CanQuery = false
		s.Duration = 0
		s.Neutral = true
		s.Parent = map
	end
	return told
end

local DEEP = 12
local function flood(pools, material)
	for _, pool in pools do
		for _, r in pool.at do
			local size = Vector3.new(r[3] - r[1], DEEP, r[4] - r[2])
			local at = CFrame.new((r[1] + r[3]) / 2, pool.y - DEEP / 2, (r[2] + r[4]) / 2)
			workspace.Terrain:FillBlock(at, size, material)
		end
	end
end

return function()
	assert(not game:GetService("RunService"):IsRunning(), "Stop the playtest first, maps are set up in edit mode")
	local data = read(script.Data)
	local name = data.name
	local names, need = {}, 0
	local function want(list)
		for _, item in list do
			names[item.n] = true
			need += 1
		end
	end
	want(data.ground)
	for _, kit in data.kits do
		want(kit.p)
	end
	-- The fresh import carries the same name, only a finished map has the mark.
	local old
	for _, child in workspace:GetChildren() do
		if child.Name == name and child:GetAttribute("JoltCADMap") then
			old = child
		end
	end
	local found, count = find(names, old)
	if count < need then
		local missing = {}
		for n in names do
			if not found[n] and #missing < 5 then
				table.insert(missing, n)
			end
		end
		error(
			`{need - count} of {need} meshes are missing, such as {table.concat(missing, ", ")}. `
				.. `Import {name}.glb first with File > Import 3D, Merge Meshes off. Nothing was changed`,
			0
		)
	end
	local History = game:GetService("ChangeHistoryService")
	local token = History:TryBeginRecording("JoltCADMap", `Set up {name}`)
	assert(token, "Studio is busy with another change, try again")
	local map = Instance.new("Folder")
	map.Name = name
	local ok, told = pcall(function()
		local told = build(data, map, found)
		map:SetAttribute("JoltCADMap", true)
		if #data.water > 0 then
			map:SetAttribute("Water", Http:JSONEncode(data.water))
		end
		if old then
			local wet = old:GetAttribute("Water")
			if wet then
				flood(Http:JSONDecode(wet), Enum.Material.Air)
			end
			local before = Storage:FindFirstChild(name .. "_Previous")
			if before then
				before:Destroy()
			end
			old.Name = name .. "_Previous"
			old.Parent = Storage
		end
		if #data.water > 0 then
			flood(data.water, Enum.Material.Water)
			workspace.Terrain.WaterColor = Color3.fromHex(data.water[1].color)
			workspace.Terrain.WaterWaveSize = 0.05
		end
		local doors = script:FindFirstChild("Doors")
		if doors and #Tags:GetTagged("JoltCADDoor") > 0 then
			doors = doors:Clone()
			doors.Disabled = false
			doors.Parent = map
		end
		-- The imported meshes are kept for the next time, out of sight.
		local kit = Storage:FindFirstChild(name .. "_Kit")
		local roots = {}
		for _, part in found do
			local top = part
			while top.Parent ~= workspace and top.Parent ~= Storage do
				top = top.Parent
			end
			roots[top] = true
		end
		if not (kit and roots[kit]) then
			if kit then
				kit:Destroy()
			end
			kit = new("Folder", name .. "_Kit", Storage)
			for _, part in found do
				part.Parent = kit
			end
			for top in roots do
				if top:IsA("Model") and not top:FindFirstChildWhichIsA("BasePart", true) then
					top:Destroy()
				end
			end
		end
		map.Parent = workspace
		return told
	end)
	History:FinishRecording(
		token,
		if ok then Enum.FinishRecordingOperation.Commit else Enum.FinishRecordingOperation.Cancel
	)
	if not ok then
		map:Destroy()
		error(told, 0)
	end
	local text = `{name} stands: {told.things} things from {need} meshes, {told.blocks} blocks and {told.floor} floor wedges for collision, {told.lamps} lamps`
	for _, s in workspace:GetDescendants() do
		if s:IsA("SpawnLocation") and data.spawn and not s:IsDescendantOf(map) then
			text ..= `. {s:GetFullName()} is another spawn, players may start there`
		elseif s.Name == "Baseplate" and s:IsA("BasePart") then
			text ..= ". There is still a Baseplate, delete it if it shows"
		end
	end
	print(text)
	return text
end
