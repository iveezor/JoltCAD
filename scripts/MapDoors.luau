-- Doors of a JoltCAD map swing open for anyone who comes close. Runs on each player's own device.
-- Their leaves never block, so nothing here matters for the server.
local Tags = game:GetService("CollectionService")
local Players = game:GetService("Players")
local NEAR = 9
local map = script.Parent
local doors = {}

local function add(door)
	if door:IsDescendantOf(map) and not doors[door] then
		doors[door] = { shut = door:GetPivot(), now = 0 }
	end
end
Tags:GetInstanceAddedSignal("JoltCADDoor"):Connect(add)
Tags:GetInstanceRemovedSignal("JoltCADDoor"):Connect(function(door)
	doors[door] = nil
end)
for _, door in Tags:GetTagged("JoltCADDoor") do
	add(door)
end

game:GetService("RunService").Heartbeat:Connect(function(dt)
	local people = {}
	for _, player in Players:GetPlayers() do
		local root = player.Character and player.Character:FindFirstChild("HumanoidRootPart")
		if root then
			table.insert(people, root.Position)
		end
	end
	for door, state in doors do
		local goal = 0
		for _, p in people do
			if (p - state.shut.Position).Magnitude < NEAR then
				goal = 1
				break
			end
		end
		if state.now ~= goal then
			state.now = if goal == 1 then math.min(1, state.now + dt * 3) else math.max(0, state.now - dt * 2)
			local k = state.now * state.now * (3 - 2 * state.now)
			door:PivotTo(state.shut * CFrame.Angles(0, math.rad(door:GetAttribute("Swing") or 95) * k, 0))
		end
	end
end)
