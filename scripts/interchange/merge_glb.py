"""Rebase standard glTF indices when joining selected assembly sections."""

from __future__ import annotations

from .common import FILE_MAX, read, require, write
from .gltf import Model, glb, pad


def shift(item, key, offset):
    if key in item:
        item[key] += offset


def combine(stage, sections):
    root = {
        "asset": {"version": "2.0", "generator": "JoltCAD interchange"},
        "scene": 0,
        "scenes": [{"nodes": []}],
    }
    binary = bytearray()
    allowed = {"KHR_materials_unlit", "KHR_mesh_quantization", "KHR_texture_transform"}
    arrays = (
        "bufferViews",
        "accessors",
        "images",
        "textures",
        "samplers",
        "materials",
        "meshes",
        "nodes",
        "skins",
        "animations",
        "cameras",
    )
    for section in sections:
        model = Model.from_glb(read(stage / section["folder"] / "Scene.glb"))
        doc = model.doc
        require(len(doc.get("scenes", [])) == 1, "combine requires one scene per section")
        for key in ("extensionsUsed", "extensionsRequired"):
            if doc.get(key):
                require(set(doc[key]) <= allowed, "combine would reindex unknown extension data")
                root[key] = sorted(set(root.get(key, [])) | set(doc[key]))
        offsets = {k: len(root.get(k, [])) for k in arrays}
        for view in doc["bufferViews"]:
            view["byteOffset"] = view.get("byteOffset", 0) + len(binary)
        for acc in doc["accessors"]:
            shift(acc, "bufferView", offsets["bufferViews"])
            if "sparse" in acc:
                for k in ("indices", "values"):
                    shift(acc["sparse"][k], "bufferView", offsets["bufferViews"])
        for image in doc.get("images", []):
            shift(image, "bufferView", offsets["bufferViews"])
        for texture in doc.get("textures", []):
            shift(texture, "source", offsets["images"])
            shift(texture, "sampler", offsets["samplers"])
        for material in doc.get("materials", []):
            for container in (material, material.get("pbrMetallicRoughness", {})):
                for key in (
                    "baseColorTexture",
                    "metallicRoughnessTexture",
                    "normalTexture",
                    "occlusionTexture",
                    "emissiveTexture",
                ):
                    if key in container:
                        shift(container[key], "index", offsets["textures"])
            # Studio sidecar indices have no corresponding file in the combined GLB.
            if isinstance(material.get("extras"), dict):
                material["extras"].pop("joltMaps", None)
        for mesh in doc["meshes"]:
            for p in mesh["primitives"]:
                shift(p, "indices", offsets["accessors"])
                shift(p, "material", offsets["materials"])
                for attrs in [p["attributes"], *p.get("targets", [])]:
                    for key in attrs:
                        attrs[key] += offsets["accessors"]
        for name, array in (("node", "nodes"), ("clip", "animations"), ("skin", "skins")):
            for i, item in enumerate(doc.get(array, [])):
                item["name"] = section["id"] + "." + (item.get("name") or f"{name}{i}")
        for node in doc["nodes"]:
            for key in ("mesh", "skin", "camera"):
                shift(node, key, offsets["meshes" if key == "mesh" else key + "s"])
            if "children" in node:
                node["children"] = [i + offsets["nodes"] for i in node["children"]]
        for skin in doc.get("skins", []):
            shift(skin, "skeleton", offsets["nodes"])
            shift(skin, "inverseBindMatrices", offsets["accessors"])
            skin["joints"] = [i + offsets["nodes"] for i in skin["joints"]]
        for clip in doc.get("animations", []):
            for channel in clip["channels"]:
                shift(channel["target"], "node", offsets["nodes"])
            for sampler in clip["samplers"]:
                for key in ("input", "output"):
                    shift(sampler, key, offsets["accessors"])
        root["scenes"][0]["nodes"].extend(i + offsets["nodes"] for i in doc["scenes"][0]["nodes"])
        for key in arrays:
            if doc.get(key):
                root.setdefault(key, []).extend(doc[key])
        require(len(binary) + len(model.binary) <= FILE_MAX, "combined GLB exceeds 128 MiB")
        binary.extend(pad(model.binary))
    root["buffers"] = [{"byteLength": len(binary)}]
    raw = glb(root, binary)
    model = Model.from_glb(raw)
    require(model.triangles == sum(s["triangles"] for s in sections), "merged triangle count mismatch")
    write(stage / "Combined.glb", raw)
