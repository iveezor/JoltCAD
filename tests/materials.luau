-- From the repository root: lune run tests/materials.luau
-- Exercise the preview decoder with Roblox data types and simulated AssetService.
local roblox = require("@lune/roblox")
local luau = require("@lune/luau")
local fs = require("@lune/fs")
local serde = require("@lune/serde")
local Instance = roblox.Instance
local function fixture(roughness, configure)
    local doc = {
        asset={generator="JoltCAD"}, textures={{source=0}}, images={{}},
        meshes={}, nodes={}, materials={}, accessors={}, bufferViews={},
    }
    local bytes = ""
    local function attribute(kind, width, value)
        table.insert(doc.bufferViews,{buffer=0, byteOffset=#bytes, byteLength=#value})
        table.insert(doc.accessors,{
            bufferView=#doc.accessors, count=3, type=kind, componentType=width,
            min={0,0,0}, max={1,1,1},
        })
        bytes ..= value
    end
    attribute("VEC3",5126,string.pack("<fffffffff",0,0,0, 1,0,0, 0,1,1))
    attribute("VEC3",5126,string.rep(string.pack("<fff",0,-0.707107,0.707107),3))
    attribute("VEC2",5126,string.pack("<ffffff",0,0, 1,0, 0,1))
    attribute("SCALAR",5123,string.pack("<I2I2I2",0,1,2))
    bytes ..= "\0\0"
    for i,m in {0,0,1} do
        doc.meshes[i] = {primitives={{
            attributes={POSITION=0,NORMAL=1,TEXCOORD_0=2}, indices=3, material=m,
        }}}
    end
    for i,m in {0,0,1,2} do doc.nodes[i]={mesh=m,name="part"..i} end
    for i=1,2 do
        doc.materials[i]={pbrMetallicRoughness={
            baseColorFactor={0.21404114,0.0,1.0,1.0}, metallicFactor=0.25, roughnessFactor=roughness,
            baseColorTexture=if i==2 then {index=0} else nil,
        }}
    end
    if configure==true then
        doc.images[2]={}
        doc.images[3]={}
        doc.textures[2]={source=1}
        doc.textures[3]={source=2}
        doc.materials[2].normalTexture={index=1}
        doc.materials[2].pbrMetallicRoughness.metallicRoughnessTexture={index=2}
    elseif configure then configure(doc) end
    local meta=serde.encode("json",doc)
    meta ..= string.rep(" ",(-#meta)%4)
    return string.pack("<c4I4I4I4c4","glTF",2,28+#meta+#bytes,#meta,"JSON") .. meta
        .. string.pack("<I4c4",#bytes,"BIN\0") .. bytes
end

local calls, texels = {}, 0
local service = {}
function service:CreateEditableMesh()
    return setmetatable({}, {__index=function() return function() return 1 end end})
end
function service:CreateMeshPartAsync()
    return Instance.new("MeshPart")
end
function service:CreateEditableImage(opts)
    texels+=1
    assert(opts.Size==roblox.Vector2.new(1,1))
    return {Size=opts.Size,WritePixelsBuffer=function(self, pos, size, buf)
        assert(pos==roblox.Vector2.zero and size==self.Size)
        self.pixel=buffer.tostring(buf)
    end}
end
function service:CreateEditableImageAsync(content)
    return {uri=content.Uri}
end
function service:CreateSurfaceAppearanceAsync(maps)
    table.insert(calls,maps)
    if self.disabled then error("PBR unavailable") end
    return Instance.new("SurfaceAppearance")
end
local env=table.clone(roblox)
env.Content={fromObject=function(object) return object end,fromUri=roblox.Content.fromUri}
env.game={GetService=function(_,name)
    if name=="AssetService" then return service end
    assert(name=="HttpService")
    return {JSONDecode=function(_,raw) return serde.decode("json",raw) end}
end}
local build=luau.load(fs.readFile("scripts/StudioPreview.luau").."\nreturn buildJoltPreview",
    {environment=env, injectGlobals=true})()
local function preview(texture)
    local model=Instance.new("Model")
    table.clear(calls)
    texels=0
    local n,t,stats=build(model,fixture(0.5),{["Texture001.png"]=texture})
    assert(n==4 and t==4 and #calls==2 and texels==3)
    assert(calls[1].ColorMap.pixel==string.char(255,255,255,255))
    assert(calls[1].MetalnessMap.pixel==string.char(64,64,64,255))
    assert(calls[1].RoughnessMap.pixel==string.char(128,128,128,255))
    assert(calls[1].MetalnessMap==calls[2].MetalnessMap)
    assert(calls[1].RoughnessMap==calls[2].RoughnessMap)
    for _,part in model:GetChildren() do
        assert(math.abs(part.Color.R-0.5)<0.00001 and part.Color.G==0 and part.Color.B==1)
        local sa=part:FindFirstChildOfClass("SurfaceAppearance")
        if service.disabled then
            assert(not sa and stats.fallback==4 and stats.pbr==0 and stats.reason:find("PBR unavailable"))
        else
            assert(sa.Color==part.Color and #part:GetChildren()==1)
            assert(stats.pbr==4 and stats.fallback==0 and stats.reason==nil)
        end
    end
    return model
end
local uri="rbxtemp://example"
local content=roblox.Content.fromUri(uri)
preview(uri)
assert(calls[2].ColorMap.uri==uri)
preview(content)
assert(calls[2].ColorMap==content)
table.clear(calls)
local mapped={["Texture001.png"]=uri,["Texture002.png"]="rbxtemp://normal",
              ["Texture003M.png"]="rbxtemp://metal",["Texture003R.png"]="rbxtemp://rough"}
build(Instance.new("Model"),fixture(0.5,true),mapped)
assert(calls[2].NormalMap.uri==mapped["Texture002.png"])
assert(calls[2].MetalnessMap.uri==mapped["Texture003M.png"])
assert(calls[2].RoughnessMap.uri==mapped["Texture003R.png"])
mapped["Texture003R.png"]=nil
local ok,reason=pcall(build,Instance.new("Model"),fixture(0.5,true),mapped)
assert(not ok and tostring(reason):find("Texture003R.png",1,true))
service.disabled=true
assert(preview(uri).part4.TextureID==uri)
assert(preview(content).part4.TextureContent==content)
for _,case in {{-0.1,"invalid material factors"},{1.1,"invalid material factors"},{0.5,"include Texture001.png"}} do
    local ok,reason=pcall(build,Instance.new("Model"),fixture(case[1]),{})
    assert(not ok and tostring(reason):find(case[2],1,true))
end
-- GLB packs roughness and metalness together. Studio needs separate images,
-- and the later material's base color is file 4 even though its GLB index is 2.
local function mapped(normal,count)
    return fixture(1,function(doc)
        doc.images={{},{},{}}
        doc.textures={{source=0},{source=1},{source=2}}
        doc.extras={joltTextureCount=if count==nil then 4 else count}
        for i,mat in doc.materials do
            local pbr=mat.pbrMetallicRoughness
            pbr.metallicFactor=1
            pbr.metallicRoughnessTexture={index=0}
            if i==2 then pbr.baseColorTexture.index=2 end
            mat.normalTexture={index=1}
            mat.extras={joltMaps={rough=1,metal=2,normal=normal,color=if i==2 then 4 else nil}}
        end
    end)
end
local files={
    ["Texture001.png"]="rbxtemp://rough",
    ["Texture002.png"]="rbxtemp://metal",
    ["Texture003.png"]="rbxtemp://normal",
    ["Texture004.png"]="rbxtemp://color",
}
local raw=mapped(3)
for _,asContent in {false,true} do
    if asContent then
        for name,path in files do files[name]=roblox.Content.fromUri(path) end
    end
    service.disabled=false
    table.clear(calls)
    texels=0
    local _,_,stats=build(Instance.new("Model"),raw,files)
    assert(stats.pbr==4 and stats.fallback==0 and #calls==2 and texels==1)
    assert(calls[1].ColorMap.pixel==string.char(255,255,255,255))
    local function channel(value)
        return if asContent then value.Uri else value.uri
    end
    assert(channel(calls[2].ColorMap)=="rbxtemp://color")
    for _,maps in calls do
        assert(channel(maps.RoughnessMap)=="rbxtemp://rough")
        assert(channel(maps.MetalnessMap)=="rbxtemp://metal")
        assert(channel(maps.NormalMap)=="rbxtemp://normal")
        assert(maps.NormalMap==calls[1].NormalMap)
    end
    service.disabled=true
    local model=Instance.new("Model")
    local _,_,fallback=build(model,raw,files)
    assert(fallback.pbr==0 and fallback.fallback==4)
    if asContent then
        assert(model.part4.TextureContent==files["Texture004.png"])
    else
        assert(model.part4.TextureID==files["Texture004.png"])
    end
end
service.disabled=false
for _,id in {0,1.5,5,2049,"3"} do
    local ok,reason=pcall(build,Instance.new("Model"),mapped(id),files)
    local expected=if id==0 then "invalid texture index" else "invalid index or count"
    assert(not ok and tostring(reason):find(expected,1,true))
end
for _,count in {false,-1,1.5,3,2049,"4"} do
    local ok,reason=pcall(build,Instance.new("Model"),mapped(3,count),files)
    assert(not ok and tostring(reason):find("invalid index or count",1,true))
end
files["Texture003.png"]=nil
local ok,reason=pcall(build,Instance.new("Model"),raw,files)
assert(not ok and tostring(reason):find("include Texture003.png",1,true))
print("Verified sRGB tint, scalar and four-channel PBR maps, both image routes, cloning and fallback")
