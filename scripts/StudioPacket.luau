-- Used by scripts/studio_agent.py. The packet is data only.
-- Preview validation builds a detached model and destroys it before returning.
local function previewJoltPacket(packet, insert, stage)
    local run = game:GetService("RunService")
    local service = game:GetService("AssetService")
    local codec = game:GetService("EncodingService")
    local function bytes(text) return codec:Base64Decode(buffer.fromstring(text)) end
    local function editable(name, img)
        local w,h=img.width,img.height
        assert(w%1==0 and h%1==0 and w>0 and h>0 and w<=1024 and h<=1024, "Invalid size for "..name)
        local pixels=bytes(img.rgba)
        assert(buffer.len(pixels)==w*h*4, "Invalid RGBA buffer for "..name)
        local image=assert(service:CreateEditableImage({Size=Vector2.new(w,h)}), "Studio image memory exhausted")
        image:WritePixelsBuffer(Vector2.zero,image.Size,pixels)
        return image
    end
    local function edit()
        assert(run:IsStudio() and not run:IsRunning(), "Studio Edit mode required")
    end
    edit()
    local model=Instance.new("Model")
    model.Name="JoltCAD Preview (temporary)"
    model.Archivable=false
    model:SetAttribute("JoltCADTemporary",true)
    local images={}
    local function dispose()
        model:Destroy()
        for _,im in images do im:Destroy() end
    end
    local ok,result=pcall(function()
        local textures={}
        local n=0
        for name, img in packet.images do
            local im=editable(name,img)
            images[name]=im
            textures[name]=Content.fromObject(im)
            n+=1
        end
        local parts,triangles,materials=buildJoltPreview(model,buffer.tostring(bytes(packet.glb)),textures)
        if packet.effects then
            applyJoltEffects(model,packet.effects,{temporary=textures,recording=false,lighting=false,
                previewTime=if stage and not packet.view.live then packet.view.time else nil})
        end
        local counts={}
        for _,obj in model:GetDescendants() do
            counts[obj.ClassName]=(counts[obj.ClassName] or 0)+1
        end
        edit()
        return {parts=parts,triangles=triangles,materials=materials,localImages=n,instances=counts,inserted=insert==true}
    end)
    if not ok then dispose() error(result,0) end
    if stage then
        local staged, reply = pcall(stage, packet, model, result)
        if not staged then dispose() error(reply, 0) end
        return reply
    end
    if insert~=true then dispose() return result end
    local history=game:GetService("ChangeHistoryService")
    local token=history:TryBeginRecording("JoltCADPreview","Insert temporary JoltCAD preview")
    if not token then dispose() error("Finish the current Studio edit and retry") end
    local placed,reason=pcall(function() model.Parent=workspace end)
    if not placed then dispose() end
    history:FinishRecording(token, if placed then Enum.FinishRecordingOperation.Commit else Enum.FinishRecordingOperation.Cancel)
    if not placed then error(reason,0) end
    game:GetService("Selection"):Set({model})
    return result
end
