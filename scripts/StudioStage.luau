-- Native reference frames run only in the dedicated, local JoltCADStage place.
-- Capture spans two MCP requests. A unique token prevents concurrent captures
-- from restoring each other's camera or removing an unrelated preview.
local function joltStage()
    local run = game:GetService("RunService")
    local marker = workspace:FindFirstChild("JoltCADStage_v1")
    assert(run:IsStudio() and not run:IsRunning() and game.PlaceId == 0
        and marker and marker:IsA("Configuration"), "Open the local JoltCADStage.rbxlx in Edit mode")
    return marker
end

local function restoreJoltStage(token)
    joltStage()
    local model = workspace:FindFirstChild("JoltCAD Native " .. token)
    if not model then return "absent" end
    assert(model:IsA("Model") and model:GetAttribute("JoltCADTemporary") == true
        and model:GetAttribute("CaptureId") == token, "Foreign stage object")
    local camera = workspace.CurrentCamera
    local lighting = game:GetService("Lighting")
    for _, key in {"ClockTime", "Brightness", "GlobalShadows", "Ambient", "OutdoorAmbient",
        "GeographicLatitude", "ShadowSoftness", "EnvironmentDiffuseScale",
        "EnvironmentSpecularScale", "ExposureCompensation"} do
        lighting[key] = model:GetAttribute(key)
    end
    lighting.LightingStyle = Enum.LightingStyle[model:GetAttribute("LightingStyle")]
    local grade = lighting:FindFirstChildOfClass("ColorGradingEffect")
    if grade and model:GetAttribute("Grading") ~= nil then grade.Enabled = model:GetAttribute("Grading") end
    camera.FieldOfViewMode = Enum.FieldOfViewMode[model:GetAttribute("FieldOfViewMode")]
    camera.FieldOfView = model:GetAttribute("FieldOfView")
    camera.CFrame = model:GetAttribute("View")
    camera.Focus = model:GetAttribute("Focus")
    model:Destroy()
    return "restored"
end

local function captureJoltStage(packet, model, result)
    local marker = joltStage()
    for _, child in workspace:GetChildren() do
        assert(child == marker or child == workspace.CurrentCamera or child == workspace.Terrain,
            "Native reference needs an empty stage. Check the scene before retrying.")
    end
    local cam = workspace.CurrentCamera
    local size = cam.ViewportSize
    assert(size.X > 1 and size.Y > 1, "Studio viewport is unavailable")
    local profile = packet.effects.camera
    local center = Vector3.new(table.unpack(profile.center))
    local half = Vector3.new(table.unpack(profile.half))
    assert(half.X >= 0 and half.Y >= 0 and half.Z >= 0 and half.Magnitude < 1e7
        and center.Magnitude < 1e8 and profile.verticalFov == 50
        and type(profile.fit) == "number" and math.abs(profile.fit - 0.81) < 1e-6, "Invalid camera envelope")
    local az = math.rad(packet.view.az)
    local el = math.rad(packet.view.el)
    local right = Vector3.new(math.cos(az), 0, -math.sin(az))
    local eye = Vector3.new(math.sin(az) * math.cos(el), math.sin(el), math.cos(az) * math.cos(el))
    local up = eye:Cross(right)
    local distance = 0
    for x = -1, 1, 2 do
        for y = -1, 1, 2 do
            for z = -1, 1, 2 do
                local p = half * Vector3.new(x, y, z)
                local span = math.max(math.abs(p:Dot(right)) * size.Y / size.X, math.abs(p:Dot(up)))
                distance = math.max(distance, p:Dot(eye) +
                    math.max(span / (profile.fit * math.tan(math.rad(profile.verticalFov / 2))), 0.1 / 0.28))
            end
        end
    end
    local view = CFrame.fromMatrix(center + eye * distance, right, up, eye)
    local lighting = game:GetService("Lighting")
    local settings = joltLightingProfile(packet.effects.lighting)
    local token = packet.view.token
    model.Name = "JoltCAD Native " .. token
    model:SetAttribute("CaptureId", token)
    model:SetAttribute("FieldOfViewMode", cam.FieldOfViewMode.Name)
    model:SetAttribute("FieldOfView", cam.FieldOfView)
    model:SetAttribute("View", cam.CFrame)
    model:SetAttribute("Focus", cam.Focus)
    for key in settings do
        model:SetAttribute(key, if key == "LightingStyle" then lighting[key].Name else lighting[key])
    end
    -- Studio migrates old place files with the Retro tonemapper. Match
    -- modern places by using the default curve only for this capture.
    local grade = lighting:FindFirstChildOfClass("ColorGradingEffect")
    if grade then model:SetAttribute("Grading", grade.Enabled) end
    model.Parent = workspace
    -- Clean up if the local client disconnects before requesting restoration.
    task.delay((packet.view.live or 30) + 15, function()
        if model.Parent == workspace then pcall(restoreJoltStage, token) end
    end)
    local ok, err = pcall(function()
        if grade then grade.Enabled = false end
        for key, value in settings do lighting[key] = value end
        cam.FieldOfViewMode = Enum.FieldOfViewMode.Vertical
        cam.FieldOfView = profile.verticalFov
        cam.Focus = CFrame.new(center)
        cam.CFrame = view
        task.wait(0.75)
        assert(model.Parent == workspace and cam.ViewportSize == size
            and (cam.CFrame.Position - view.Position).Magnitude < 0.002
            and cam.CFrame.LookVector:Dot(-eye) > 0.999999 and math.abs(cam.FieldOfView - 50) < 0.001,
            "Camera moved or viewport resized during capture")
        result.viewport = {size.X, size.Y}
        result.captureId = token
    end)
    if not ok then
        restoreJoltStage(token)
        error(err, 0)
    end
    return result
end
