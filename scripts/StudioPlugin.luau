-- The importer reads data files only. It never executes code from a chosen file.
local studio = game:GetService("StudioService")
local selection = game:GetService("Selection")
local history = game:GetService("ChangeHistoryService")
local run = game:GetService("RunService")
local toolbar = plugin:CreateToolbar("JoltCAD")
local previewButton = toolbar:CreateButton("JoltPreview",
    "Select Model.glb together with Effects.json and the exported PNGs. Adds a temporary static model.", "", "Preview")
local effectsButton = toolbar:CreateButton("JoltEffects",
    "Select one imported Model, then open Effects.json with permanent image IDs.", "", "Apply FX")
local lightingButton = toolbar:CreateButton("JoltLighting",
    "Also set place lighting on the next Apply FX. Off by default. Never changes lighting in Preview.", "", "Include lighting")
local wantLighting, busy = false, false
lightingButton.Click:Connect(function()
    if busy then return end
    wantLighting = not wantLighting
    lightingButton:SetActive(wantLighting)
end)
local function readJSON(file)
    assert(file.Size <= 4*1024*1024, "Effects.json exceeds 4 MiB")
    return game:GetService("HttpService"):JSONDecode(file:GetBinaryContents())
end
local function requireEdit()
    assert(not run:IsRunning(), "Stop the playtest before importing")
end
local function preview()
    local files = studio:PromptImportFilesAsync({"glb","json","png"})
    if not files or #files == 0 then return end
    local picked, images = {}, {}
    for _, file in files do
        local name = file.Name
        assert(not picked[name], "Duplicate file " .. name)
        picked[name] = file
        if name:match("^Effect%d+%.png$") or name:match("^Texture%d+[RM]?%.png$") then
            images[name] = file:GetTemporaryId()
        end
    end
    local glb = assert(picked["Model.glb"], "Choose Model.glb, Effects.json and the exported PNGs together. For rigs use File > Import.")
    assert(glb.Size <= 100*1024*1024, "Use File > Import for GLB files over 100 MiB")
    local data = if picked["Effects.json"] then readJSON(picked["Effects.json"]) else nil
    requireEdit()
    local model = Instance.new("Model")
    model.Name = "JoltCAD Preview (temporary)"
    model.Archivable = false
    model:SetAttribute("JoltCADTemporary",true)
    -- File handles own the local URIs. Keep them for the lifetime of this preview.
    model.Destroying:Connect(function() table.clear(picked) end)
    local ok, count, triangles, materials = pcall(function()
        local n, t, m = buildJoltPreview(model,glb:GetBinaryContents(),images)
        if data then applyJoltEffects(model,data,{temporary=images,recording=false,lighting=false}) end
        requireEdit()
        return n, t, m
    end)
    if not ok then model:Destroy() error(count,0) end
    local token = history:TryBeginRecording("JoltCADPreview","Insert temporary JoltCAD preview")
    if not token then model:Destroy() error("Finish the active Studio edit first") end
    local placed, message = pcall(function() model.Parent = workspace end)
    if not placed then model:Destroy() end
    history:FinishRecording(token, if placed then Enum.FinishRecordingOperation.Commit else Enum.FinishRecordingOperation.Cancel)
    if not placed then error(message,0) end
    selection:Set({model})
    if materials.fallback > 0 then
        warn("JoltCAD used plain materials on", materials.fallback, "parts.", materials.reason)
    end
    print("JoltCAD preview only. Use File > Import to save. Parts:",count,"Triangles:",triangles,
        if data then "Effects applied" else "No Effects.json selected")
end
local function apply()
    local chosen = selection:Get()
    assert(#chosen==1 and chosen[1]:IsA("Model") and not chosen[1]:GetAttribute("JoltCADTemporary"),
        "Select one model imported through File > Import")
    local model = chosen[1]
    local file = studio:PromptImportFileAsync({"json"})
    if not file then return end
    local data = readJSON(file)
    requireEdit()
    local current=selection:Get()
    assert(model:IsDescendantOf(workspace) and #current == 1 and current[1] == model, "Re-select the imported model")
    local lighting = wantLighting
    applyJoltEffects(model, data, {lighting=lighting})
    wantLighting = false
    lightingButton:SetActive(false)
    print("JoltCAD applied",#data.items,"effects to",model.Name)
end
local function click(button,fn)
    button.Click:Connect(function()
        if busy then return end
        busy = true
        local ok, reason = pcall(function() requireEdit() fn() end)
        button:SetActive(false)
        busy = false
        if not ok then warn("JoltCAD: " .. tostring(reason)) end
    end)
end
click(previewButton,preview)
click(effectsButton,apply)
