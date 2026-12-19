"""Deterministic three-view, opaque diffuse preview. Size and visual gates are independent."""

from __future__ import annotations

import math

from .common import require
from .geometry import add, bounds, cross, dot, inverse_affine, mul, sub, transform, transpose, unit, zup
from .gltf import load_image, MAX_PIXELS

VIEWS = ((0, -1, 0), (1, 0, 0), (0.64, -0.84, 0.55))
SIDE = 160


def frame(extent, direction):
    eye = unit(direction)
    right = unit(cross((0, 0, 1), eye))
    up = cross(eye, right)
    mid = mul(add(*extent), 0.5)
    size = sub(extent[1], extent[0])
    diameter = max(sum(abs(v * x) for v, x in zip(axis, size)) for axis in (right, up))
    require(diameter > 1e-16, "empty or degenerate visual extent")
    scale = (SIDE - 8) / diameter
    return (mid, mul(right, scale), mul(up, -scale), eye)


def normal_rows(m):
    a, b, c = m[:3], m[4:7], m[8:11]
    det = dot(a, cross(b, c))
    if abs(det) <= 1e-25:
        return None
    inv_det = 1.0 / det
    return (mul(cross(b, c), inv_det), mul(cross(c, a), inv_det), mul(cross(a, b), inv_det))


def render(model, extent):
    from PIL import Image

    out = Image.new("RGBA", (SIDE * len(VIEWS), SIDE))
    dst = out.load()
    textures, pixels = {}, 0
    work = 0
    for column, direction in enumerate(VIEWS):
        mid, right, up, eye = frame(extent, direction)
        light = unit(add(eye, (0.35, -0.25, 0.65)))
        zbuf = [-math.inf] * SIDE**2
        col_offset = SIDE * column
        for index, _, prim, positions, faces in model.parts:
            attrs = prim["attributes"]
            skin = model.get("nodes", index).get("skin")
            m = model.world[index]
            if skin is None:
                weights = None
                points = [sub(p, mid) for p in model.world_points(index, prim, positions)]
            else:
                weights = list(model.influences(prim, skin))
                points = [sub(p, mid) for p in model.skinned_points(skin, positions, weights)]
            proj = [(dot(p, right) + SIDE * 0.5, dot(p, up) + SIDE * 0.5, dot(p, eye)) for p in points]
            uv = model.rows(attrs["TEXCOORD_0"]) if "TEXCOORD_0" in attrs else None
            mat = model.get("materials", prim["material"]) if "material" in prim else {}
            pbr = mat.get("pbrMetallicRoughness", {})
            tint = pbr.get("baseColorFactor", [1] * 4)[:3]
            texture = pbr.get("baseColorTexture")
            tex_px = None
            tex_w = tex_h = 0
            if texture and uv:
                source = model.get("textures", texture["index"]).get("source")
                if source is not None:
                    if source not in textures:
                        im = load_image(model.image(source))
                        pixels += im.width * im.height
                        require(pixels <= MAX_PIXELS, "preview exceeds image pixel budget")
                        rgb_im = im.convert("RGB")
                        textures[source] = (rgb_im.width, rgb_im.height, rgb_im.load())
                    tex_w, tex_h, tex_px = textures[source]
            shading = None
            if "NORMAL" in attrs:
                normals = model.rows(attrs["NORMAL"])
                if skin is None:
                    inv = transpose(inverse_affine(m))
                    shading = [dot(unit(zup(transform(inv, n))), light) for n in normals]
                else:
                    matrices = model.skin_matrices(skin)
                    cache = {}
                    shading = []
                    for n, group in zip(normals, weights):
                        key = tuple(sorted(group.items()))
                        if key not in cache:
                            sm = [0.0] * 12
                            for joint, weight in key:
                                jm = matrices[joint]
                                for k in range(12):
                                    sm[k] += jm[k] * weight
                            cache[key] = normal_rows(sm)
                        rows = cache[key]
                        if rows is None:
                            shading.append(None)
                        else:
                            tn = (dot(rows[0], n), dot(rows[1], n), dot(rows[2], n))
                            r = math.sqrt(dot(tn, tn))
                            shading.append(dot(zup(mul(tn, 1.0 / r)), light) if r > 1e-20 else None)
            for a, b, c in faces:
                x0, y0, z0 = proj[a]
                x1, y1, z1 = proj[b]
                x2, y2, z2 = proj[c]
                area = (y1 - y2) * (x0 - x2) + (x2 - x1) * (y0 - y2)
                if abs(area) < 1e-12:
                    continue
                left, top = max(0, int(min(x0, x1, x2))), max(0, int(min(y0, y1, y2)))
                end = min(SIDE, math.ceil(max(x0, x1, x2)))
                bottom = min(SIDE, math.ceil(max(y0, y1, y2)))
                work += max(0, end - left) * max(0, bottom - top)
                require(work <= 50_000_000, "excessive raster coverage")
                if shading and shading[a] is not None and shading[b] is not None and shading[c] is not None:
                    na, nb, nc = shading[a], shading[b], shading[c]
                else:
                    na = nb = nc = dot(
                        unit(cross(sub(points[b], points[a]), sub(points[c], points[a]))), light
                    )
                if tex_px is not None:
                    ua0, ua1 = uv[a]
                    ub0, ub1 = uv[b]
                    uc0, uc1 = uv[c]
                t0, t1, t2 = tint
                for y in range(top, bottom):
                    py = y + 0.5 - y2
                    row_off = y * SIDE
                    for x in range(left, end):
                        px = x + 0.5 - x2
                        u = ((y1 - y2) * px + (x2 - x1) * py) / area
                        v = ((y2 - y0) * px + (x0 - x2) * py) / area
                        w = 1 - u - v
                        if min(u, v, w) < -1e-8:
                            continue
                        depth = z0 * u + z1 * v + z2 * w
                        j = row_off + x
                        if depth <= zbuf[j]:
                            continue
                        zbuf[j] = depth
                        illumination = 0.25 + 0.75 * max(0.0, min(1.0, na * u + nb * v + nc * w))
                        if tex_px is not None:
                            tx = (ua0 * u + ub0 * v + uc0 * w) % 1.0
                            ty = (ua1 * u + ub1 * v + uc1 * w) % 1.0
                            texel = tex_px[
                                max(0, min(tex_w - 1, int(tx * tex_w))),
                                max(0, min(tex_h - 1, int(ty * tex_h))),
                            ]
                        else:
                            texel = (255, 255, 255)
                        dst[x + col_offset, y] = (
                            round(texel[0] * (illumination * t0) ** (1 / 2.2)),
                            round(texel[1] * (illumination * t1) ** (1 / 2.2)),
                            round(texel[2] * (illumination * t2) ** (1 / 2.2)),
                            255,
                        )
    require(out.getbbox() is not None, "empty visual probe")
    return out


def compare(before, after, out, minimum=0.97, maximum=0.1):
    extent = bounds(before.extent() + after.extent())
    images = [render(model, extent) for model in (before, after)]
    for name, im in zip(("Before", "After"), images):
        im.save(out / (name + ".png"))
    px_a, px_b = images[0].load(), images[1].load()
    views = []
    for i, label in enumerate(("front", "right", "threeQuarter")):
        both = either = error = 0
        for x in range(SIDE * i, SIDE * (i + 1)):
            for y in range(SIDE):
                a, b = px_a[x, y], px_b[x, y]
                either += bool(a[3] or b[3])
                if a[3] and b[3]:
                    both += 1
                    error += (a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2 + (a[2] - b[2]) ** 2
        overlap = both / either if either else 1.0
        rmse = math.sqrt(error / (3 * both)) / 255 if both else 0.0
        views.append(
            {
                "view": label,
                "silhouetteIoU": overlap,
                "diffuseRmse": rmse,
                "coveredPixels": either,
                "pass": overlap >= minimum and rmse <= maximum,
            }
        )
    return {
        "views": views,
        "pass": all(v["pass"] for v in views),
        "minimumIoU": minimum,
        "maximumRmse": maximum,
        "mode": "rest geometry, opaque diffuse with base texture, orthographic",
    }
