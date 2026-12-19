-- Trusted motion math shared by temporary Edit previews and the Play client.
-- Cache metadata once per attachment, avoid per-frame descendant scans.
-- Transparency profiles only depend on opacity, regardless of speed or tint.
-- Release a palette as soon as no active ribbon still references it.
local joltPalettes = setmetatable({}, {__mode="v"})
local function joltBaseMotion(item)
    if item:IsA("Beam") then
        local speed = item:GetAttribute("Speed")
        if speed then
            local opacity = item:GetAttribute("Opacity")
            local phases = joltPalettes[opacity] or {}
            joltPalettes[opacity] = phases
            return {speed=speed, opacity=opacity, phases=phases}
        end
        local center = item:GetAttribute("WaveCenter")
        if center then
            return {
                center=center, opacity=item:GetAttribute("Opacity"),
                radius=item:GetAttribute("Radius"), width=item:GetAttribute("Width"),
                delay=item:GetAttribute("Delay"), duration=item:GetAttribute("Duration"),
                period=item:GetAttribute("Period"),
            }
        end
    elseif item:IsA("ImageLabel") then
        local fps, float = item:GetAttribute("FPS"), item:GetAttribute("Float")
        if fps or float then
            local columns = item:GetAttribute("Columns") or 1
            return {
                fps=fps, float=float, columns=columns,
                count=columns * (item:GetAttribute("Rows") or 1), last=-1,
            }
        end
    end
    return nil
end

-- A proxy stays inside the generated folder so undo and replacement
-- never have to delete arbitrary descendants of an imported rig.
local function joltMotion(item)
    if item:IsA("Attachment") and not item:GetAttribute("WaveOrbit") then
        local offset = item:GetAttribute("BoneOffset")
        local drift = item:GetAttribute("JoltDrift")
        if drift then
            return {
                boneOffset = offset, drift = drift, rest = item:GetAttribute("JoltRest"),
                fork = item:GetAttribute("JoltFork"), phase = item:GetAttribute("JoltPhase"),
                side = item:GetAttribute("JoltSide"), up = item:GetAttribute("JoltUp"),
                period = item:GetAttribute("JoltPeriod"),
            }
        end
        if offset then return {boneOffset = offset} end
    end
    local v = joltBaseMotion(item)
    local pulse = item:GetAttribute("PulsePhase")
    if pulse then
        v = v or {}
        v.pulse = pulse
        v.timing = item:GetAttribute("PulseTiming")
        v.widths = item:GetAttribute("PulseWidths")
        v.band = item:GetAttribute("PulseBand")
    end
    return v
end

local function joltFollow(point, offset)
    local ref = point:FindFirstChild("JoltBone")
    local bone = ref and ref.Value
    if not bone or not bone.Parent or not point.Parent then return nil end
    return point.Parent.CFrame:ToObjectSpace(bone.TransformedWorldCFrame * offset)
end

local function joltHarmonic(elapsed, period, hz, seed)
    if period > 0 then hz = math.max(1, math.floor(hz * period + 0.5)) / period end
    return math.sin(((elapsed * hz % 1) + seed) * 2 * math.pi)
end

-- Coordinates are expressed in the attachment's original rest axes. A
-- branch inherits the same two harmonics as its root on the main stroke.
local function joltDeflect(v, elapsed)
    local p, d, f = v.period, v.drift, v.fork
    local u = d.Z * joltHarmonic(elapsed, p, 2, d.X)
    local w = d.Z * joltHarmonic(elapsed, p, 2, d.Y)
    if f.X > 0 then
        local phase = v.phase
        local angle = 2 * math.pi * phase.X + 0.13 * joltHarmonic(elapsed, p, 1.5, phase.Y)
        local wiggle = f.Y + f.Z * joltHarmonic(elapsed, p, 2.5, phase.Z)
        local a, b = math.cos(angle), math.sin(angle)
        u += f.X * a - wiggle * b
        w += f.X * b + wiggle * a
    end
    return CFrame.new(v.side * u + v.up * w)
end

local function joltGain(v, elapsed)
    local period, at = v.timing.Y, v.timing.X
    local flicker = 0.50 + 0.32 * joltHarmonic(elapsed, period, 6, v.pulse.X)
        + 0.18 * joltHarmonic(elapsed, period, 11, v.pulse.Y)
    local boost = 1
    if at >= 0 then
        local dt = elapsed - at
        if period > 0 then dt -= period * math.floor(dt / period + 0.5) end
        local width = if period > 0 then math.min(0.12, period * 0.16) else 0.12
        boost = 0.25 + 0.75 * math.exp(-(dt / width)^2)
    end
    return (1 - v.pulse.Z * flicker) * boost
end

local function joltPulse(opacity, phase)
    local points = table.create(17)
    for i = 0, 16 do
        local x = i / 16
        local glow = (0.5 + 0.5 * math.cos((x - phase) * math.pi * 2)) ^ 8
        points[i + 1] = NumberSequenceKeypoint.new(x, 1 - opacity * (0.62 + 0.38 * glow))
    end
    return NumberSequence.new(points)
end

-- Image animations keep their synchronized server time. New effects use time
-- since client start so a one-shot wave can play even on a late join.
local function joltPoseItem(item, v, clock, elapsed)
    if v.boneOffset or v.drift then
        local cf = if v.boneOffset then joltFollow(item, v.boneOffset) else v.rest
        if cf then item.CFrame = if v.drift then cf * joltDeflect(v, elapsed) else cf end
        return false
    end
    if v.pulse then
        local gain = joltGain(v, elapsed)
        local level = v.timing.Z * gain
        if v.band then
            local phase = v.band.X - (elapsed * v.band.Y % 1)
            level *= 0.62 + 0.38 * (0.5 + 0.5 * math.cos(phase * 2 * math.pi)) ^ 8
        end
        item.Brightness = level
        if v.widths and not v.center then
            local width = 0.72 + 0.28 * gain
            item.Width0, item.Width1 = v.widths.X * width, v.widths.Y * width
        end
    end
    if v.speed then
        -- Bound allocation even on high refresh displays. Reuse sequences
        -- after a cycle instead of building fresh keypoints on every frame.
        local phase = math.floor((elapsed * v.speed % 1) * 64 + 0.5) % 64
        if phase ~= v.last then
            v.phases[phase] = v.phases[phase] or joltPulse(v.opacity, phase / 64)
            item.Transparency = v.phases[phase]
            v.last = phase
        end
    elseif v.center then
        local age = elapsed - v.delay
        if age >= 0 and v.period > 0 then age %= v.period end
        if age <= 0 or age >= v.duration then
            if item.Enabled then item.Enabled = false end
            return v.period == 0 and age >= v.duration
        end
        local point = item.Attachment0
        if not point then return false end -- Waiting for a streamed attachment.
        local f = age / v.duration
        local radius = v.radius * (1 - (1 - f) ^ 2)
        local half = v.width * (1 - 0.65 * f) * 0.5
        -- Clamp the inner edge at the origin during the first few frames.
        local inner, outer = math.max(0, radius - half), radius + half
        local r = (outer + inner) * 0.5
        local handle = r * 0.5522847498307936 -- 4/3 * tan(pi/8), quarter-circle
        local offset = point:GetAttribute("BoneOffset")
        local center = if offset then joltFollow(point, offset) else v.center
        if not center then return false end
        point.CFrame = center + center.YVector * r
        item.CurveSize0, item.CurveSize1 = handle, handle
        item.Width0, item.Width1 = outer - inner, outer - inner
        local alpha = v.opacity * math.min(f / 0.045, 1) * (1 - f) ^ 1.5
        item.Transparency = NumberSequence.new(1 - alpha)
        item.Enabled = true
    else
        if v.fps then
            local frame = math.floor(clock * v.fps) % v.count
            if v.last ~= frame then
                item.Position = UDim2.fromScale(-(frame % v.columns), -math.floor(frame / v.columns))
                v.last = frame
            end
        end
        local gui = if item.Parent then item.Parent.Parent else nil
        if v.float and gui and gui:IsA("BillboardGui") then
            gui.StudsOffsetWorldSpace = Vector3.new(0, v.float * math.sin(((clock * 0.55) % 1) * math.pi * 2), 0)
            local scan = item.Parent:FindFirstChild("Scan")
            if scan then scan.Position = UDim2.fromScale(0, 0.982 * ((clock * 0.6) % 1)) end
        end
    end
    return false
end
