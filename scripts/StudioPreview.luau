-- Only the static, flat, indexed GLB layout produced by JoltCAD is supported.
-- All objects stay detached until the complete file and its effects validate.
local function buildJoltPreview(model, raw, textures)
    local service = game:GetService("AssetService")
    local http = game:GetService("HttpService")
    local function check(value, message)
        if not value then error("JoltCAD preview: " .. message, 0) end
        return value
    end
    check(#raw >= 28 and #raw <= 100 * 1024 * 1024, "expected Model.glb up to 100 MiB")
    local buf = buffer.fromstring(raw)
    local function u32(i) return buffer.readu32(buf, i) end
    check(u32(0) == 0x46546c67 and u32(4) == 2 and u32(8) == #raw
        and u32(16) == 0x4e4f534a, "invalid GLB header")
    local length = u32(12)
    local start = length + 28
    check(length <= 32 * 1024 * 1024 and start <= #raw and u32(start-4) == 0x004e4942
        and u32(start-8) == #raw-start, "invalid GLB chunks")
    local doc = http:JSONDecode(buffer.readstring(buf,20,length))
    check(doc.asset.generator == "JoltCAD" and not doc.skins and not doc.animations,
        "use File > Import for rigs, animations or other exporters")
    check(#doc.nodes > 0 and #doc.nodes <= 32768, "invalid object count")
    local function number(v)
        return check(type(v) == "number" and math.abs(v) <= 1e9, "invalid numeric value") and v
    end
    local function int(n, limit)
        check(type(n) == "number" and n % 1 == 0 and n >= 0 and n <= limit, "invalid index or count")
        return n
    end
    local declared = if doc.extras then doc.extras.joltTextureCount else nil
    local textureLimit = if declared == nil then 2048 else int(declared,2048)
    local function entry(list, index)
        return list[int(index, #list-1)+1]
    end
    local function accessor(index, dims, stride, kind, limit)
        local a = entry(doc.accessors,index)
        local v = entry(doc.bufferViews,a.bufferView)
        local n = int(a.count,limit)
        local offset = int(v.byteOffset or 0, #raw)
        check(v.buffer == 0 and not a.sparse and (a.byteOffset or 0)==0 and not v.byteStride
            and a.type == dims and a.componentType == kind and n*stride == v.byteLength
            and n>0 and start + offset + v.byteLength <= #raw, "unsupported accessor")
        return start + offset, n, a
    end
    local function vector(a, i)
        return Vector3.new(number(a[i]),number(a[i+1]),number(a[i+2]))
    end
    local function f32(i) return number(buffer.readf32(buf,i)) end
    local function v3(i) return Vector3.new(f32(i),f32(i+4),f32(i+8)) end
    local cache, seen, total = {}, {}, 0
    local metre = 1 / 0.28
    local function makeMesh(primitive, sign, count, offset)
        local at = primitive.attributes
        local pos, n, bounds = accessor(at.POSITION,"VEC3",12,5126,65535)
        local norm, n1 = accessor(at.NORMAL,"VEC3",12,5126,65535)
        local uv, n2 = accessor(at.TEXCOORD_0,"VEC2",8,5126,65535)
        check(n1==n and n2==n,"attribute count mismatch")
        local lo, hi = vector(bounds.min,1), vector(bounds.max,1)
        local center = (hi + lo)*0.5
        local mirror = Vector3.new(1,1,sign)
        local editable = check(service:CreateEditableMesh(), "Studio mesh memory exhausted. Use File > Import.")
        local success, part = pcall(function()
            local pids, nids, uids = table.create(n), table.create(n), table.create(n)
            for i=0,n-1 do
                pids[i+1] = editable:AddVertex((v3(pos+i*12) - center)*mirror*metre)
                nids[i+1] = editable:AddNormal(v3(norm+i*12)*mirror)
                uids[i+1] = editable:AddUV(Vector2.new(f32(uv+i*8),f32(uv+i*8+4)))
            end
            local function vertex(i) return int(buffer.readu16(buf,offset+2*i),n-1) + 1 end
            for i=0,count-1,3 do
                local a,b,c = vertex(i),vertex(i+1),vertex(i+2)
                if sign<0 then b,c=c,b end
                local face = editable:AddTriangle(pids[a],pids[b],pids[c])
                editable:SetFaceNormals(face,{nids[a],nids[b],nids[c]})
                editable:SetFaceUVs(face,{uids[a],uids[b],uids[c]})
            end
            return service:CreateMeshPartAsync(Content.fromObject(editable),{CollisionFidelity=Enum.CollisionFidelity.Box})
        end)
        editable:Destroy()
        if not success then error(part,0) end
        part.Parent=model
        return {part=part,center=center,size=(hi-lo)*metre}
    end
    local function srgb(c)
        check(number(c)>=0 and c<=1,"invalid color")
        return if c<=0.0031308 then c*12.92 else 1.055*c^(1/2.4)-0.055
    end
    -- JoltCAD writes linear scalar factors, while Studio samples data maps.
    -- Share a single opaque texel per value across the whole preview.
    local swatches, images, surfaces = {}, {}, {}
    local materials = {pbr=0, fallback=0}
    local function scalar(value)
        local byte = math.round(value*255)
        if not swatches[byte] then
            local image = assert(service:CreateEditableImage({Size=Vector2.new(1,1)}), "Studio image memory exhausted")
            image:WritePixelsBuffer(Vector2.zero,image.Size,buffer.fromstring(string.char(byte,byte,byte,255)))
            swatches[byte] = Content.fromObject(image)
        end
        return swatches[byte]
    end
    local function albedo(texture)
        if not texture then return scalar(1) end
        if typeof(texture)=="Content" then return texture end
        -- The plugin supplies temporary file IDs. Only the chosen files can
        -- reach this branch, never a URI embedded in the GLB.
        if not images[texture] then
            local image = assert(service:CreateEditableImageAsync(Content.fromUri(texture)), "Cannot decode local texture")
            images[texture] = Content.fromObject(image)
        end
        return images[texture]
    end
    local function material(part, index)
        local definition = entry(doc.materials,index)
        local pbr = definition.pbrMetallicRoughness
        local maps = definition.extras and definition.extras.joltMaps
        local color = pbr.baseColorFactor
        local metal, rough = number(pbr.metallicFactor), number(pbr.roughnessFactor)
        check(metal>=0 and metal<=1 and rough>=0 and rough<=1,"invalid material factors")
        part.Color = Color3.new(srgb(color[1]),srgb(color[2]),srgb(color[3]))
        part.Material = Enum.Material.SmoothPlastic
        local function map(slot, suffix)
            if not slot then return nil end
            local image = entry(doc.textures,slot.index).source
            local name = string.format("Texture%03d%s.png",int(image,#doc.images-1)+1,suffix)
            return check(textures[name],"include "..name.." when picking files")
        end
        local function sidecar(id)
            if id==nil then return nil end
            check(int(id,textureLimit)>=1, "invalid texture index")
            local name = string.format("Texture%03d.png",id)
            return check(textures[name],"include "..name.." when picking files")
        end
        local texture, roughMap, metalMap, normalMap
        if maps then
            texture,roughMap,metalMap,normalMap=sidecar(maps.color),sidecar(maps.rough),sidecar(maps.metal),sidecar(maps.normal)
        else
            texture = map(pbr.baseColorTexture,"")
            normalMap = map(definition.normalTexture,"")
            metalMap = map(pbr.metallicRoughnessTexture,"M")
            roughMap = map(pbr.metallicRoughnessTexture,"R")
        end
        -- Cache failures as well as successes. A disabled API or exhausted
        -- image budget should preserve color and textures and be reported.
        local surface = surfaces[index]
        if surface == nil then
            local ok, result = pcall(function()
                return assert(service:CreateSurfaceAppearanceAsync({
                    ColorMap=albedo(texture),
                    MetalnessMap=if metalMap then albedo(metalMap) else scalar(metal),
                    RoughnessMap=if roughMap then albedo(roughMap) else scalar(rough),
                    NormalMap=if normalMap then albedo(normalMap) else nil,
                }), "Studio could not create a SurfaceAppearance")
            end)
            if not ok then materials.reason = materials.reason or tostring(result):sub(1,160) end
            surface = if ok then result else false
            surfaces[index] = surface
        end
        if surface then
            local appearance = if surface.Parent then surface:Clone() else surface
            if definition.alphaMode=="MASK" or definition.alphaMode=="BLEND" then
                appearance.AlphaMode = Enum.AlphaMode.Transparency
                part.DoubleSided = true
            end
            appearance.Color = part.Color
            appearance.Parent = part
        elseif texture then
            if typeof(texture)=="Content" then part.TextureContent=texture else part.TextureID=texture end
        end
    end
    local identity = {1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1}
    for i,node in ipairs(doc.nodes) do
        check(not node.skin and not node.children and not node.translation and not node.scale
            and not node.rotation and type(node.name)=="string" and not seen[node.name], "expected unique static mesh nodes")
        seen[node.name]=true
        local mesh = entry(doc.meshes, node.mesh)
        check(#mesh.primitives==1, "expected one primitive")
        local primitive=mesh.primitives[1]
        local idx,count=accessor(primitive.indices,"SCALAR",2,5123,60000)
        total += count
        check(count%3==0 and total <= 6000000,"preview exceeds triangle budget")
        local m=node.matrix or identity
        local x,y,z = vector(m,1),vector(m,5),vector(m,9)
        local scale=Vector3.new(x.Magnitude,y.Magnitude,z.Magnitude)
        local axis=x.Unit:Cross(y.Unit)
        local dot=axis:Dot(z.Unit)
        check(math.abs(dot)>0.9999 and math.abs(x.Unit:Dot(y.Unit)) < 0.0001,"invalid transform")
        local sign=if dot<0 then -1 else 1
        local key=node.mesh*2 + (if sign<0 then 1 else 0)
        local saved=cache[key]
        local part
        if saved then
            part=saved.part:Clone()
            part.Parent=model
        else
            saved=makeMesh(primitive,sign,count,idx)
            cache[key]=saved
            part=saved.part
            material(part,primitive.material)
        end
        if part:FindFirstChildOfClass("SurfaceAppearance") then materials.pbr+=1 else materials.fallback+=1 end
        local c=saved.center
        local world=(vector(m,13)+x*c.X+y*c.Y+z*c.Z)*metre
        local size=saved.size*scale
        part.Name=node.name
        part.Anchored=true
        part.CanCollide=false
        part.Size=size
        check((part.Size-size).Magnitude<0.001, "Studio clamped the dimensions of " .. node.name)
        part.CFrame=CFrame.fromMatrix(world,x.Unit,y.Unit,axis.Unit)
        if i%100==0 then task.wait() end
    end
    return #doc.nodes, total/3, materials
end
