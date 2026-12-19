-- JoltCAD Studio sidecar importer. Shared verbatim by the Command Bar and plugin.
-- Only the animation loop below runs in a published game. No manifest text is code.

local function joltNumber(v, minimum, maximum)
    assert(type(v) == "number" and v >= minimum and v <= maximum, "Invalid effects number")
    return v
end
local function joltRGB(c)
    assert(type(c) == "table" and #c == 3, "Invalid effects color")
    for i = 1, 3 do assert(type(c[i]) == "number" and c[i] % 1 == 0, "Invalid color channel") end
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

-- A seek uses the same f32 seconds as the Rust viewer.
local function joltAnimated(group)
    local active = {}
    for _, item in group:GetDescendants() do active[item] = joltMotion(item) end
    return active
end

local function poseJoltEffects(group, seconds, active)
    local t = Vector3.new(joltNumber(seconds, 0, 3.4028234663852886e38), 0, 0).X
    for item, v in active or joltAnimated(group) do
        if not item:IsDescendantOf(group) then
            if active then active[item] = nil end
            continue
        end
        if joltPoseItem(item, v, t, t) and active then active[item] = nil end
    end
end

local function playJoltPreview(group)
    local run = game:GetService("RunService")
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
            local active = joltAnimated(group)
            local start = os.clock()
            tickConnection = run.Heartbeat:Connect(function()
                -- A deferred Destroying signal might be discarded on teardown.
                if not group:IsDescendantOf(workspace) or run:IsRunning() then
                    stop()
                    return
                end
                poseJoltEffects(group, os.clock() - start, active)
                if not next(active) then stop() end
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
    local nodes, bones = {}, {}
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
        elseif item:IsA("Bone") and not (old and item:IsDescendantOf(old)) then
            local matches = bones[item.Name] or {}
            table.insert(matches, item)
            bones[item.Name] = matches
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
    local animate = false
    local origins = {}
    local origin, part, transform, orientation, bone, boneRest
    local function mount(fx)
        part, transform, orientation, bone, boneRest = root, placement, CFrame.identity, nil, nil
        local follow = fx.follow
        if follow then
            if follow.host then part, transform = host(follow.host) end
            if follow.orientation then orientation = frame(follow.orientation).Rotation end
            if follow.bone then
                local name = follow.bone.name
                assert(type(name) == "string" and #name <= 60, "Invalid effect bone")
                local matches = bones[name] or {}
                for _, candidate in matches do
                    if #matches == 1 or (follow.host and candidate:IsDescendantOf(part)) then
                        assert(not bone, "Ambiguous effect bone " .. name)
                        bone = candidate
                    end
                end
                assert(bone, "Missing or ambiguous bone " .. name .. ". Import the rig with original names.")
                boneRest = frame(follow.bone.rest)
            end
        end
        origin = origins[part]
    end
    local function pointAt(name, cf, orbit)
        if not origin then
            local label = if part == root then "Origin" else "Origin." .. part.Name
            origin = proxy(label, part, part.CFrame, Vector3.new(0.05, 0.05, 0.05))
            origins[part] = origin
        end
        local point = create("Attachment", name, origin)
        point.CFrame = origin.CFrame:ToObjectSpace(transform * cf)
        if bone then
            local reference = create("ObjectValue", "JoltBone", point)
            reference.Value = bone
            point:SetAttribute("BoneOffset", boneRest:ToObjectSpace(cf))
            if orbit then point:SetAttribute("WaveOrbit", true) end
            animate = true
        end
        return point
    end
    local function strokePoint(name, fx, k)
        assert(type(fx.stroke) == "table" and type(fx.pulse) == "table" and type(k) == "table", "Invalid stroke data")
        local p = pointAt(name, CFrame.new(vec(k.position)))
        local drift, fork, phase = vec(k.drift), vec(k.fork), vec(k.phase)
        local side, up = vec(fx.stroke.side), vec(fx.stroke.up)
        number(drift.X, 0, 1)
        number(drift.Y, 0, 1)
        number(drift.Z, 0, 3.50001)
        number(fork.X, 0, 1e6)
        number(fork.Y, -10, 10)
        number(fork.Z, 0, 10)
        for _, axis in {"X", "Y", "Z"} do
            number(phase[axis], 0, 1)
            number(side[axis], -4e6, 4e6)
            number(up[axis], -4e6, 4e6)
        end
        assert((side.Magnitude + up.Magnitude) * (drift.Z + fork.Magnitude) < 1e8, "Stroke out of range")
        p:SetAttribute("JoltRest", p.CFrame)
        p:SetAttribute("JoltDrift", drift)
        p:SetAttribute("JoltFork", fork)
        p:SetAttribute("JoltPhase", phase)
        p:SetAttribute("JoltSide", side)
        p:SetAttribute("JoltUp", up)
        p:SetAttribute("JoltPeriod", number(fx.pulse.period, 0, 600))
        p.CFrame *= joltDeflect(joltMotion(p), 0)
        return p
    end
    local function attachment(item)
        if item.stroke then
            assert(type(item.stroke) == "table" and type(item.stroke.branches) == "table"
                and type(item.stroke.branches[1]) == "table" and type(item.stroke.branches[1][9]) == "table",
                "Invalid stroke branches")
            return strokePoint(item.name, item, item.stroke.branches[1][9])
        end
        return pointAt(item.name, CFrame.new(vec(item.position)) * orientation)
    end
    local function intensity(item, fx)
        if fx.core and not item:IsA("PointLight") then item.Brightness = number(fx.core, 0, 64) end
        local p = fx.pulse
        if not p then return end
        local a, b = number(p.phase[1], 0, 1), number(p.phase[2], 0, 1)
        local period = number(p.period, 0, 600)
        local at = number(p.impact, -1, 600)
        assert((period == 0 or period >= 0.049999) and (at == -1 or at >= 0), "Invalid impact timing")
        item:SetAttribute("PulsePhase", Vector3.new(a, b, number(p.flicker, 0, 1)))
        item:SetAttribute("PulseTiming", Vector3.new(at, period, item.Brightness))
        if item:IsA("Beam") then
            item:SetAttribute("PulseWidths", Vector3.new(item.Width0, item.Width1, 0))
        end
        animate = true
    end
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
        intensity(gui, fx)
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
        intensity(gui, fx)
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
        intensity(lamp, fx)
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
        intensity(emitter, fx)
    end

    local beamCount, waveCount = 0, 0
    local function ribbon(parent, name, a, b, color, segments, faceCamera)
        local strip = create("Beam", name, parent)
        strip.Attachment0, strip.Attachment1 = a, b
        strip.FaceCamera = faceCamera
        strip.Segments = segments
        strip.Color = color
        strip.LightInfluence = 0
        strip.LightEmission = 0.55
        strip.Texture = ""
        return strip
    end
    -- One millimeter and 1,000,000 meters, allowing f32 rounding in studs.
    local minWidth = 0.0035714
    local function fxPoint(p)
        local v = vec(p)
        assert(math.max(math.abs(v.X), math.abs(v.Y), math.abs(v.Z)) <= 3571429, "Effect position out of range")
        return v
    end
    local function endpoint(name, position, tangent)
        -- A vertical arc can have an exactly zero derivative at one end.
        local x = if tangent.Magnitude > 0 then tangent.Unit else Vector3.xAxis
        local z = x:Cross(if math.abs(x.Y) > 0.99 then Vector3.zAxis else Vector3.yAxis).Unit
        return pointAt(name, CFrame.fromMatrix(position, x, z:Cross(x), z))
    end
    local function beam(fx)
        beamCount += 1
        assert(beamCount <= 32, "Too many JoltCAD beams")
        local start, finish = fxPoint(fx.from), fxPoint(fx.to)
        local span = finish - start
        -- Converting each endpoint from meters to f32 studs can round a
        -- valid one-millimeter span down by one unit of precision.
        local tolerance = math.max(start.Magnitude, finish.Magnitude) * 2^-23
        assert(span.Magnitude > 0 and span.Magnitude + tolerance >= minWidth, "Beam endpoints too close")
        local w0, w1 = number(fx.width, minWidth, 100), number(fx.end_width, 0, 100)
        local c0, c1 = rgb(fx.color), rgb(fx.end_color)
        local lift = Vector3.yAxis * (4 * number(fx.bend, -1000, 1000))
        if fx.lift then
            local v = vec(fx.lift)
            assert(math.max(math.abs(v.X), math.abs(v.Y), math.abs(v.Z)) <= 1000, "Invalid beam lift")
            lift = 4 * v
        end
        local speed, alpha = number(fx.speed, -10, 10), number(fx.opacity, 0, 1)
        if fx.stroke then
            assert(type(fx.stroke) == "table" and type(fx.stroke.branches) == "table", "Invalid stroke branches")
            local rows = fx.stroke.branches
            assert(#rows >= 1 and #rows <= 7, "Invalid stroke count")
            local group
            for branch = 1, #rows do
                local row = rows[branch]
                assert(#row == (if branch == 1 then 17 else 6), "Invalid stroke length")
                local previous
                for i = 1, #row do
                    local k = row[i]
                    number(k.t, 0, 1.000001)
                    number(k.width, 0, 100.0001)
                    local label = fx.name .. "." .. branch .. "." .. i
                    local point = strokePoint(label, fx, k)
                    if not group then group = create("Folder", fx.name, origin) end
                    if previous then
                        local a = row[i - 1]
                        local colors = ColorSequence.new(c0:Lerp(c1, a.t), c0:Lerp(c1, k.t))
                        local strip = ribbon(group, "Beam." .. branch .. "." .. (i-1), previous, point, colors, 1, true)
                        strip.CurveSize0, strip.CurveSize1 = 0, 0
                        strip.Width0, strip.Width1 = a.width, k.width
                        strip.Transparency = NumberSequence.new(1 - alpha)
                        if speed ~= 0 then
                            strip:SetAttribute("PulseBand", Vector3.new((a.t + k.t) * 0.5, speed, 0))
                        end
                        intensity(strip, fx)
                    end
                    previous = point
                end
            end
            return
        end
        -- Elevate the quadratic 4*t*(1-t)*bend to Roblox's cubic. The handles
        -- are one third of the two signed endpoint derivatives.
        local a = endpoint(fx.name .. ".A", start, span + lift)
        local b = endpoint(fx.name .. ".B", finish, span - lift)
        local group = create("Folder", fx.name, origin)
        local function band(name, scale, tint, opacity)
            local colors = ColorSequence.new(c0:Lerp(Color3.new(1,1,1), tint), c1:Lerp(Color3.new(1,1,1), tint))
            local strip = ribbon(group, name, a, b, colors, 32, true)
            strip.Width0, strip.Width1 = w0 * scale, w1 * scale
            intensity(strip, fx)
            strip.CurveSize0, strip.CurveSize1 = (span + lift).Magnitude / 3, (span - lift).Magnitude / 3
            if speed ~= 0 then
                strip:SetAttribute("Speed", speed)
                strip:SetAttribute("Opacity", opacity)
                strip.Transparency = joltPulse(opacity, 0)
                animate = true
            else
                strip.Transparency = NumberSequence.new(1 - opacity)
            end
            return strip
        end
        band("Halo", 2.5, 0, alpha * 0.13).LightEmission = 1
        band("Beam", 1, 0, alpha)
        band("Core", 0.23, 0.45, alpha)
    end
    local function wave(fx)
        waveCount += 1
        assert(waveCount <= 16, "Too many JoltCAD waves")
        local center = fxPoint(fx.position)
        local radius = number(fx.radius, 0.035714, 500)
        local width = number(fx.width, minWidth, math.min(radius, 100))
        local color = ColorSequence.new(rgb(fx.color))
        local alpha = number(fx.opacity, 0, 1)
        local duration = number(fx.duration, 0.05, 60)
        local delay = number(fx.delay, 0, 600)
        local period = number(fx.period, 0, 600)
        assert(period == 0 or period >= duration, "Wave period is shorter than duration")
        -- Four shared tangents avoid cracks. X is tangent and Y radial, so
        -- the ring stays on the model's ground plane even after rotation.
        local axes = {Vector3.xAxis, Vector3.zAxis, -Vector3.xAxis, -Vector3.zAxis}
        local points = {}
        for i, radial in axes do
            local cf = CFrame.new(center) * orientation * CFrame.fromMatrix(Vector3.zero, axes[i % 4 + 1], radial, Vector3.yAxis)
            points[i] = pointAt(fx.name .. "." .. i, cf, true)
        end
        local group = create("Folder", fx.name, origin)
        for i, point in points do
            local arc = ribbon(group, "Arc" .. i, point, points[i % 4 + 1], color, 16, false)
            arc.Enabled = false
            intensity(arc, fx)
            arc:SetAttribute("WaveCenter", point.CFrame)
            arc:SetAttribute("Radius", radius)
            arc:SetAttribute("Width", width)
            arc:SetAttribute("Opacity", alpha)
            arc:SetAttribute("Duration", duration)
            arc:SetAttribute("Delay", delay)
            arc:SetAttribute("Period", period)
        end
        animate = true
    end

    local function build()
        local factories = {panel = panel, hologram = hologram, light = light, particles = particles,
            beam = beam, wave = wave}
        for _, fx in data.items do
            assert(type(fx.name) == "string" and #fx.name <= 64, "Invalid effect name")
            local factory = assert(factories[fx.kind], "Unknown JoltCAD effect")
            mount(fx)
            factory(fx)
            if fx.spill then
                local spill = fx.spill
                light({name = fx.name .. ".Spill", position = spill.position, color = spill.color,
                    range = spill.range, brightness = spill.brightness, pulse = fx.pulse, stroke = fx.stroke})
            end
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
            player.Source = joltMotionSource .. [==[
-- Client only. One shared clock, no frame listener after all one-shots end.
local group = script.Parent
local active = {}
local started = workspace:GetServerTimeNow()
local heartbeat = game:GetService("RunService").Heartbeat
local tickConnection
local function stop()
    if tickConnection then
        tickConnection:Disconnect()
        tickConnection = nil
    end
end
local function tickMotion()
    local clock = workspace:GetServerTimeNow()
    local elapsed = math.max(0, clock - started)
    for item, v in active do
        if joltPoseItem(item, v, clock, elapsed) then active[item] = nil end
    end
    if not next(active) then stop() end
end
local function add(item)
    local v = joltMotion(item)
    if v then
        active[item] = v
        if not tickConnection then tickConnection = heartbeat:Connect(tickMotion) end
    end
end
local added = group.DescendantAdded:Connect(add)
local removed = group.DescendantRemoving:Connect(function(item)
    active[item] = nil
    if not next(active) then stop() end
end)
for _, item in group:GetDescendants() do add(item) end
script.Destroying:Connect(function()
    stop()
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
    local useLighting = options.lighting == true and data.lighting ~= nil and data.lighting.enabled == true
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
