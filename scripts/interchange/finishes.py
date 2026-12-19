"""Current-engine optical material import. Geometry-only users need no modern material commands."""

from __future__ import annotations

import math

from .common import finite, number, require, vector, xyz
from .editable import srgb

FIELDS = {
    "KHR_materials_ior": {"ior": "ior"},
    "KHR_materials_anisotropy": {
        "anisotropyStrength": "anisotropy",
        "anisotropyRotation": "angle",
        "anisotropyTexture": "brush",
    },
    "KHR_materials_clearcoat": {
        "clearcoatFactor": "coat",
        "clearcoatRoughnessFactor": "coat_rough",
        "clearcoatTexture": "coat_map",
        "clearcoatNormalTexture": "coat_normal",
    },
    "KHR_materials_volume": {
        "thicknessFactor": "thickness",
        "thicknessTexture": "thickness_map",
        "attenuationColor": "attenuation",
        "attenuationDistance": "distance",
    },
    "KHR_materials_transmission": {"transmissionFactor": "transmission"},
    "KHR_materials_sheen": {"sheenColorFactor": "sheen", "sheenRoughnessFactor": "sheen_rough"},
    "KHR_materials_iridescence": {
        "iridescenceFactor": "iridescence",
        "iridescenceThicknessMaximum": "film_nm",
        "iridescenceThicknessMinimum": "film_min",
    },
    "KHR_materials_emissive_strength": {"emissiveStrength": "strength"},
}


def apply(plan, mat, name, rgb):
    options = {}
    mode = mat.get("alphaMode", "OPAQUE")
    require(mode in ("OPAQUE", "BLEND", "MASK"), "unsupported alpha mode")
    if mode != "OPAQUE":
        options.update(alpha=mode.lower(), opacity=number(rgb[3]))
        if mode == "MASK":
            options["cutoff"] = number(mat.get("alphaCutoff", 0.5))
    elif rgb[3] != 1:
        plan.loss(name, "baseColorFactor.a", "unreferenced opaque alpha retained only in snapshot")
    strength = 1.0
    for ext, block in mat.get("extensions", {}).items():
        if ext not in FIELDS:
            plan.loss(name, ext, "extension retained only in snapshot")
            continue
        for field, value in block.items():
            key = FIELDS[ext].get(field)
            if key is None:
                plan.loss(name, f"{ext}.{field}", "unsupported optical field kept in snapshot")
            elif key in ("brush", "coat_map", "coat_normal", "thickness_map"):
                options[key] = plan.texture(name, key, value)
            elif key in ("sheen", "attenuation"):
                options[key] = srgb(vector(value))
                plan.loss(name, key, "linear tint rounded to 8-bit sRGB")
            elif key == "angle":
                options[key] = number(math.degrees(finite(value)))
            elif key == "strength":
                strength = finite(value, 10000)
            elif key == "film_min":
                if value != block.get("iridescenceThicknessMaximum", 400):
                    plan.loss(name, "film thickness range", "using the upper thickness bound")
            else:
                options[key] = number(value)
    extras = mat.get("extras", {})
    if isinstance(extras, dict):
        medium = extras.get("joltMedium", {})
        if medium:
            options["membrane"] = number(medium.get("membrane", 0))
            options["thickness"] = number(medium.get("thicknessMeters", 0))
            scatter = vector(medium.get("scatteringLengthsMeters", [0, 0, 0]))
            if any(scatter):
                options["scatter"] = xyz(scatter)
        detail = extras.get("joltDetail", {})
        for key in ("triplanar", "flakes", "grain"):
            if key in detail:
                options[key] = number(detail[key])
    if options:
        plan.material_lines.append(
            f"finish {name} " + " ".join(f"{k}={v}" for k, v in sorted(options.items()))
        )
    emission = vector(mat.get("emissiveFactor", [0, 0, 0]))
    if any(emission) or mat.get("emissiveTexture"):
        tex = (
            plan.texture(name, "emission", mat["emissiveTexture"]) if mat.get("emissiveTexture") else "-"
        )
        plan.material_lines.append(f"emission {name} {srgb(emission)} {number(strength)} {tex}")
        plan.loss(name, "emission", "linear tint rounded to 8-bit sRGB")
