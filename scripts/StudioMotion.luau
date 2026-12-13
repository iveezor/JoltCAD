-- Trusted motion math shared by temporary Edit previews and the Play client.
-- Cache metadata once per attachment, avoid per-frame descendant scans.
-- Transparency profiles only depend on opacity, regardless of speed or tint.
-- Release a palette as soon as no active ribbon still references it.
local joltPalettes = setmetatable({}, {__mode="v"})
local function joltMotion(item)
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
        point.CFrame = v.center + v.center.YVector * r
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
