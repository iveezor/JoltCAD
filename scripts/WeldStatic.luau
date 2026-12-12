-- Optional Studio Command Bar utility, for a single selected static prop.
-- Keeps the Model anchored at its root. Unanchor that root only if physics is desired.
local Selection = game:GetService("Selection")
local History = game:GetService("ChangeHistoryService")
local selected = Selection:Get()
assert(not game:GetService("RunService"):IsRunning(), "Use edit mode")
assert(#selected == 1 and selected[1]:IsA("Model"), "Select one imported Model")
local model = selected[1]
local parts = {}
for _, child in model:GetDescendants() do
    assert(not (child:IsA("Bone") or child:IsA("JointInstance") or child:IsA("Constraint")
        or child:IsA("WeldConstraint") or child:IsA("Humanoid") or child:IsA("AnimationController")),
        "Only a fresh, unrigged, unconstrained static prop can be welded")
    if child:IsA("BasePart") then
        assert(child:IsA("MeshPart") and #child:GetConnectedParts(false) == 0, "Expected independent MeshParts")
        table.insert(parts, child)
    end
end
assert(#parts > 1, "Nothing to join")
table.sort(parts, function(a,b) return a.Size.Magnitude > b.Size.Magnitude end)
local root = model.PrimaryPart or parts[1]
local token = assert(History:TryBeginRecording("TesseraltoStatic", "Join Tesseralto prop"), "Cannot start undo recording")
local ok, message = pcall(function()
    root.Anchored = true
    model.PrimaryPart = root
    for _, part in parts do
        if part ~= root then
            local weld = Instance.new("WeldConstraint")
            weld.Name = "TesseraltoJoin"
            weld.Part0, weld.Part1 = root, part
            weld.Parent = root
            part.Anchored = false
        end
    end
end)
History:FinishRecording(token, if ok then Enum.FinishRecordingOperation.Commit else Enum.FinishRecordingOperation.Cancel)
assert(ok, message)
print("Tesseralto joined", #parts, "MeshParts in", model.Name)
