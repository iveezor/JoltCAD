-- JoltCAD Studio sidecar importer. Shared verbatim by the Command Bar and plugin.
-- Only the animation loop below runs in a published game. No manifest text is code.

local function joltNumber(v, minimum, maximum)
    assert(type(v) == "number" and v >= minimum and v <= maximum, "Invalid effects number")
    return v
end
local function joltRGB(c)
    return Color3.fromRGB(joltNumber(c[1], 0, 255), joltNumber(c[2], 0, 255), joltNumber(c[3], 0, 255))
end
-- The native reference view and opt-in Apply FX use exactly the same solar
-- angle, environment contributions and exposure. Neither replaces the sky.
local function joltLightingProfile(env)
    local ambient = joltRGB(env.ambient)
    return {
        ClockTime = joltNumber(env.clock, 0, 24), GlobalShadows = true,
        Brightness = joltNumber(env.brightness, 0, 10),
        Ambient = ambient, OutdoorAmbient = ambient,
        GeographicLatitude = 41.733333, ShadowSoftness = 0.2,
        LightingStyle = Enum.LightingStyle.Realistic,
        EnvironmentDiffuseScale = 1, EnvironmentSpecularScale = 1,
        ExposureCompensation = 0,
    }
end

-- Edit mode has no running client scripts. Cache the small set of animated
-- labels once per preview. A seek uses the same f32 seconds as the Rust viewer.
local function joltLabels(group)
    local active = {}
    for _, label in group:GetDescendants() do
        if not label:IsA("ImageLabel") then continue end
        local fps, float = label:GetAttribute("FPS"), label:GetAttribute("Float")
        if not (fps or float) then continue end
        local columns = label:GetAttribute("Columns") or 1
        active[label] = {
            fps = fps, float = float, columns = columns,
            count = columns * (label:GetAttribute("Rows") or 1), last = -1,
        }
    end
    return active
end

local function poseJoltEffects(group, seconds, active)
    local t = Vector3.new(joltNumber(seconds, 0, 3.4028234663852886e38), 0, 0).X
    for label, v in active or joltLabels(group) do
        if not label:IsDescendantOf(group) then continue end
        if v.fps then
            local index = math.floor(t * v.fps) % v.count
            if v.last ~= index then
                label.Position = UDim2.fromScale(-(index % v.columns), -math.floor(index / v.columns))
                v.last = index
            end
        end
        local gui = label.Parent.Parent
        if v.float and gui and gui:IsA("BillboardGui") then
            gui.StudsOffsetWorldSpace = Vector3.new(0, v.float * math.sin(((t * 0.55) % 1) * math.pi * 2), 0)
            local scan = label.Parent:FindFirstChild("Scan")
            if scan then scan.Position = UDim2.fromScale(0, 0.982 * ((t * 0.6) % 1)) end
        end
    end
end

local function playJoltPreview(group)
    local run = game:GetService("RunService")
    local active = joltLabels(group)
    local tickConnection
    local function stop()
        if tickConnection then
            tickConnection:Disconnect()
            tickConnection = nil
        end
    end
    -- No global connection for a detached validation. Undo pauses playback,
    -- redo starts again, and destruction also releases the instance listeners.
    local function refresh()
        if not group:IsDescendantOf(workspace) or run:IsRunning() then
            stop()
        elseif not tickConnection then
            local start = os.clock()
            tickConnection = run.Heartbeat:Connect(function()
                -- A deferred Destroying signal might be discarded on teardown.
                if not group:IsDescendantOf(workspace) or run:IsRunning() then
                    stop()
                    return
                end
                poseJoltEffects(group, os.clock() - start, active)
            end)
        end
    end
    group.AncestryChanged:Connect(refresh)
    group.Destroying:Connect(stop)
    refresh()
end

local function applyJoltEffects(model, data, options)
    options = options or {}
    local run = game:GetService("RunService")
    local history = game:GetService("ChangeHistoryService")
    local lighting = game:GetService("Lighting")
    assert(run:IsStudio() and not run:IsRunning(), "Apply JoltCAD effects in Studio Edit mode")
    assert(model and model:IsA("Model"), "Select one imported Model")
    assert(data.schema == "joltcad.effects.v1" and data.unit == "stud", "Unsupported JoltCAD effects data")
    assert(type(data.items) == "table" and #data.items <= 128, "Invalid effects list")
    assert(type(data.assets) == "table" and #data.assets <= 128, "Invalid image list")

    local owner = "joltcad.effects.v1"
    local old
    local nodes = {}
    for _, child in model:GetChildren() do
        if child.Name == "JoltCADEffects" then
            assert(not old and child:IsA("Folder") and child:GetAttribute("GeneratedBy") == owner,
                "Conflicting JoltCADEffects child. Move it aside before importing.")
            old = child
            for _, item in old:GetDescendants() do
                assert(item:GetAttribute("GeneratedBy") == owner,
                    "Move your custom children outside the generated effects folder before replacing it")
            end
        end
    end
    for _, item in model:GetDescendants() do
        if item:IsA("MeshPart") and not (old and item:IsDescendantOf(old)) then
            local previous = nodes[item.Name]
            nodes[item.Name] = if previous == nil then item else false
        end
    end
    local number, rgb = joltNumber, joltRGB
    local function vec(v)
        assert(#v == 3, "Invalid vector")
        return Vector3.new(number(v[1], -1e9, 1e9), number(v[2], -1e9, 1e9), number(v[3], -1e9, 1e9))
    end
    local function frame(t)
        assert(#t == 12, "Invalid frame")
        for i = 1, 12 do
            number(t[i], -1e9, 1e9)
        end
        local cf = CFrame.new(table.unpack(t))
        assert(math.abs(cf.XVector.Magnitude - 1) < 0.001 and math.abs(cf.YVector.Magnitude - 1) < 0.001
            and (cf.XVector:Cross(cf.YVector) - cf.ZVector).Magnitude < 0.001
            and math.abs(cf.ZVector.Magnitude - 1) < 0.001, "Invalid orientation")
        return cf
    end
    local function host(anchor)
        local part = nodes[anchor.name]
        assert(part, "Missing or duplicate MeshPart " .. anchor.name .. ". Preserve names and turn Merge Meshes off.")
        local expected = vec(anchor.size)
        for _, axis in { "X", "Y", "Z" } do
            assert(math.abs(part.Size[axis] - expected[axis]) <= math.max(0.025, expected[axis] * 0.015),
                "Size mismatch on " .. anchor.name .. ". Reimport with Scale Unit set to Meters.")
        end
        return part, part.CFrame * frame(anchor.frame):Inverse()
    end

    local images = {}
    local missing = {}
    local ids = options.assets or {}
    local temporary = options.temporary or {}
    for _, asset in data.assets do
        local id = tostring(ids[asset.file] or ids[asset.png] or asset.id or "")
        local temp = temporary[asset.png]
        local uri
        if temp then
            -- Prefer the chosen local frame sheet during a temporary preview.
            uri = temp
        elseif id ~= "" then
            id = string.gsub(id, "^rbxassetid://", "")
            assert(string.match(id, "^[1-9]%d*$") and #id <= 20, "Invalid image asset ID for " .. asset.file)
            uri = "rbxassetid://" .. id
        else
            table.insert(missing, asset.png .. " (" .. asset.file .. ")")
        end
        images[asset.file] = { uri = uri, width = asset.width, height = asset.height }
    end
    assert(#missing == 0, "Map Roblox image IDs in assets or use local plugin preview for " .. table.concat(missing, ", "))

    local root, placement = host(data.anchor)
    local folder = Instance.new("Folder")
    folder.Name = "JoltCADEffects"
    folder:SetAttribute("GeneratedBy", owner)
    local function create(class, name, parent)
        local obj = Instance.new(class)
        obj.Name = name
        obj:SetAttribute("GeneratedBy", owner)
        obj.Parent = parent
        return obj
    end
    local function proxy(name, part, cf, size)
        local carrier = create("Part", name, folder)
        carrier.Transparency = 1
        carrier.Massless = true
        carrier.CastShadow = false
        carrier.CanCollide = false
        carrier.CanTouch = false
        carrier.CanQuery = false
        carrier.RootPriority = -127
        carrier.Size = size
        carrier.CFrame = cf
        local weld = create("WeldConstraint", "Follow", carrier)
        weld.Part0 = part
        weld.Part1 = carrier
        return carrier
    end
    local origin
    local function attachment(item)
        if not origin then
            origin = proxy("Origin", root, root.CFrame, Vector3.new(0.05, 0.05, 0.05))
        end
        local point = create("Attachment", item.name, origin)
        point.CFrame = origin.CFrame:ToObjectSpace(placement * CFrame.new(vec(item.position)))
        return point
    end
    local animate = false
    local function image(gui, sheet)
        local asset = assert(images[sheet.file], "Unresolved sheet " .. sheet.file)
        local cols = number(sheet.cols, 1, 4096)
        local rows = number(sheet.rows, 1, 4096)
        local w = number(asset.width, 1, 4096) / cols
        local h = number(asset.height, 1, 4096) / rows
        assert(w % 1 == 0 and h % 1 == 0 and cols % 1 == 0 and rows % 1 == 0, "Invalid sprite grid")
        -- Use normalized cropping to tolerate Studio resizing the source PNG.
        local crop = create("Frame", "Crop", gui)
        crop.BackgroundTransparency = 1
        crop.BorderSizePixel = 0
        crop.Size = UDim2.fromScale(1, 1)
        crop.ClipsDescendants = true
        local label = create("ImageLabel", "Art", crop)
        label.BackgroundTransparency = 1
        label.BorderSizePixel = 0
        label.ScaleType = Enum.ScaleType.Stretch
        label.Size = UDim2.fromScale(cols, rows)
        if typeof(asset.uri) == "Content" then
            label.ImageContent = asset.uri
        else
            label.Image = asset.uri
        end
        if rows * cols > 1 then
            label:SetAttribute("Columns", cols)
            label:SetAttribute("Rows", rows)
            label:SetAttribute("FPS", number(sheet.fps, 0.01, 60))
            animate = true
        end
        return label, w, h
    end
    local function panel(fx)
        local part, transform = host(fx.host)
        local surface = fx.surface
        local width = number(surface.width, 0.001, 2048)
        local height = number(surface.height, 0.001, 2048)
        -- Back is local +Z. Recess the transparent carrier so the displayed
        -- face lies 0.004 studs above the original, including sealed splits.
        local cf = transform * frame(surface.frame) * CFrame.new(0, 0, -0.006)
        local carrier = proxy(fx.name, part, cf, Vector3.new(width, height, 0.02))
        local gui = create("SurfaceGui", "Panel", carrier)
        gui.Face = Enum.NormalId.Back
        gui.SizingMode = Enum.SurfaceGuiSizingMode.FixedSize
        gui.AlwaysOnTop = false
        gui.LightInfluence = 0
        gui.Brightness = 1
        local label, w, h = image(gui, fx.sheet)
        gui.CanvasSize = Vector2.new(w, h)
        label.ImageTransparency = 1 - number(fx.opacity, 0, 1)
    end
    local function hologram(fx)
        local gui = create("BillboardGui", "Hologram", attachment(fx))
        gui.Size = UDim2.fromScale(number(fx.width, 0.001, 1e6), number(fx.height, 0.001, 1e6))
        gui.AlwaysOnTop = false
        gui.LightInfluence = 0
        gui.Brightness = 1
        local label = image(gui, fx.sheet)
        label.ImageColor3 = rgb(fx.color)
        label.ImageTransparency = 0.30
        label:SetAttribute("Float", fx.height * 0.055)
        local scan = create("Frame", "Scan", label.Parent)
        scan.Size = UDim2.fromScale(1, 0.018)
        scan.BorderSizePixel = 0
        scan.BackgroundColor3 = label.ImageColor3
        scan.BackgroundTransparency = 0.44
        scan.ZIndex = 2
        animate = true
    end
    local lightCount = 0
    local function light(fx)
        lightCount += 1
        assert(lightCount <= 16, "Too many JoltCAD lights")
        local lamp = create("PointLight", "Light", attachment(fx))
        lamp.Color = rgb(fx.color)
        lamp.Range = number(fx.range, 0, 60.0001)
        lamp.Brightness = number(fx.brightness, 0, 10)
        lamp.Shadows = false
    end
    local function ramp(a, peak, b)
        return NumberSequence.new({
            NumberSequenceKeypoint.new(0, a),
            NumberSequenceKeypoint.new(0.22, peak),
            NumberSequenceKeypoint.new(1, b),
        })
    end
    local textures = {fire = "fire_main.dds", smoke = "smoke_main.dds", sparks = "fire_sparks_main.dds"}
    local particlesAlive = 0
    local function particles(fx)
        local preset = fx.preset
        assert(textures[preset], "Invalid particle preset")
        local emitter = create("ParticleEmitter", preset, attachment(fx))
        local uri = if fx.sprite then assert(images[fx.sprite], "Unresolved sprite").uri
            else "rbxasset://textures/particles/" .. textures[preset]
        if typeof(uri) == "Content" then
            emitter.TextureContent = uri
        else
            emitter.Texture = uri
        end
        emitter.Rate = number(fx.rate, 1, 400)
        emitter.Lifetime = NumberRange.new(number(fx.life, 0.00999, 20))
        -- Account for a decimal JSON representation of f32 lifetimes.
        particlesAlive += math.ceil(fx.rate * fx.life - 0.00025)
        assert(particlesAlive <= 2048, "Particle budget exceeded")
        local speed = number(fx.speed, 0, 358)
        local size = number(fx.size, 0, 10.001)
        emitter.Speed = NumberRange.new(speed * 0.8, speed * 1.2)
        emitter.EmissionDirection = Enum.NormalId.Top
        emitter.LightInfluence = 0
        emitter.Color = ColorSequence.new(rgb(fx.color))
        emitter.Enabled = true
        if preset == "fire" then
            emitter.SpreadAngle = Vector2.new(20, 20)
            emitter.Size = ramp(size * 0.65, size, 0)
            emitter.Transparency = ramp(0.20, 0.15, 1)
            emitter.Color = ColorSequence.new({
                ColorSequenceKeypoint.new(0, rgb(fx.color):Lerp(Color3.new(1, 1, 0.8), 0.65)),
                ColorSequenceKeypoint.new(0.40, rgb(fx.color)),
                ColorSequenceKeypoint.new(1, rgb(fx.color):Lerp(Color3.new(0.08, 0.02, 0), 0.78)),
            })
            emitter.LightEmission = if fx.sprite then 0.4 else 0.78
            if not fx.sprite then emitter.Brightness = 2 end
            emitter.RotSpeed = NumberRange.new(-26, 26)
        elseif preset == "smoke" then
            emitter.SpreadAngle = Vector2.new(30, 30)
            emitter.Size = NumberSequence.new(size * 0.55, size * 1.4)
            emitter.Transparency = ramp(1, 0.58, 1)
            emitter.Rotation = NumberRange.new(-180, 180)
            emitter.RotSpeed = NumberRange.new(-19, 19)
        else
            emitter.SpreadAngle = Vector2.new(50, 50)
            emitter.Size = NumberSequence.new(size, 0)
            emitter.Transparency = ramp(0, 0.05, 1)
            emitter.Acceleration = Vector3.new(0, -3 / 0.28, 0)
            emitter.LightEmission = 0.45
        end
    end

    local function build()
        local factories = {panel = panel, hologram = hologram, light = light, particles = particles}
        for _, fx in data.items do
            assert(type(fx.name) == "string" and #fx.name <= 64, "Invalid effect name")
            local factory = assert(factories[fx.kind], "Unknown JoltCAD effect")
            factory(fx)
        end
        if animate and options.temporary then
            if options.previewTime ~= nil then
                poseJoltEffects(folder, options.previewTime)
            elseif options.animate ~= false then
                playJoltPreview(folder)
            end
        elseif animate and options.animate ~= false then
            local player = create("Script", "JoltCADMotion", folder)
            player.RunContext = Enum.RunContext.Client
            player.Source = [==[
-- Client-only, one animation loop for every sheet and hologram in this import.
local group = script.Parent
local active = {}
local function add(item)
    if not item:IsA("ImageLabel") then return end
    local fps = item:GetAttribute("FPS")
    local float = item:GetAttribute("Float")
    if not (fps or float) then return end
    local columns = item:GetAttribute("Columns") or 1
    active[item] = {
        fps = fps, float = float, columns = columns,
        count = columns * (item:GetAttribute("Rows") or 1), last = -1,
    }
end
local added = group.DescendantAdded:Connect(add)
local removed = group.DescendantRemoving:Connect(function(item) active[item] = nil end)
for _, item in group:GetDescendants() do add(item) end
local tickConnection = game:GetService("RunService").Heartbeat:Connect(function()
    if not next(active) then return end
    local t = workspace:GetServerTimeNow()
    for label, v in active do
        if v.fps then
            local frame = math.floor(t * v.fps) % v.count
            if v.last ~= frame then
                label.Position = UDim2.fromScale(-(frame % v.columns), -math.floor(frame / v.columns))
                v.last = frame
            end
        end
        local gui = if label.Parent then label.Parent.Parent else nil
        if v.float and gui and gui:IsA("BillboardGui") then
            gui.StudsOffsetWorldSpace = Vector3.new(0, v.float * math.sin(((t * 0.55) % 1) * math.pi * 2), 0)
            local scan = label.Parent:FindFirstChild("Scan")
            if scan then scan.Position = UDim2.fromScale(0, 0.982 * ((t * 0.6) % 1)) end
        end
    end
end)
script.Destroying:Connect(function()
    tickConnection:Disconnect()
    added:Disconnect()
    removed:Disconnect()
    table.clear(active)
end)
]==]
        end
    end
    -- Stage all instances, image lookups and script permissions off the DataModel.
    local prepared, failure = pcall(build)
    if not prepared then
        folder:Destroy()
        error(failure, 0)
    end
    local useLighting = options.lighting == true and data.lighting.enabled == true
    local before = {}
    local token
    if options.recording ~= false then
        token = history:TryBeginRecording("JoltCADEffects", "Apply JoltCAD effects")
        if not token then
            folder:Destroy()
            error("Cannot begin an undo recording. Finish the previous Studio edit first.")
        end
    end
    local ok, message = pcall(function()
        if old then old.Parent = nil end
        folder.Parent = model
        if useLighting then
            for key, value in joltLightingProfile(data.lighting) do
                local previous = lighting[key]
                lighting[key] = value
                before[key] = previous
            end
        end
    end)
    if not ok then
        folder:Destroy()
        if old then old.Parent = model end
        for key, value in before do lighting[key] = value end
    end
    if token then
        history:FinishRecording(token, if ok then Enum.FinishRecordingOperation.Commit else Enum.FinishRecordingOperation.Cancel)
    end
    if not ok then error(message, 0) end
    return folder
end
