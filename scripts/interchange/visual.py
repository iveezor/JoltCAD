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


def render(model, extent):
    from PIL import Image

    out = Image.new("RGBA", (SIDE * len(VIEWS), SIDE))
    textures, pixels = {}, 0
    work = 0
    for column, direction in enumerate(VIEWS):
        mid, right, up, eye = frame(extent, direction)
        light = unit(add(eye, (0.35, -0.25, 0.65)))
        zbuf = [-math.inf] * SIDE**2
        for index, _, prim, positions, faces in model.parts:
            attrs = prim["attributes"]
            m = model.world[index]
            points = [sub(p, mid) for p in model.world_points(index, prim, positions)]
            proj = [(dot(p, right) + SIDE * 0.5, dot(p, up) + SIDE * 0.5, dot(p, eye)) for p in points]
            uv = model.rows(attrs["TEXCOORD_0"]) if "TEXCOORD_0" in attrs else None
            mat = model.get("materials", prim["material"]) if "material" in prim else {}
            pbr = mat.get("pbrMetallicRoughness", {})
            tint = pbr.get("baseColorFactor", [1] * 4)[:3]
            texture = pbr.get("baseColorTexture")
            image = None
            if texture and uv:
                source = model.get("textures", texture["index"]).get("source")
                if source is not None:
                    if source not in textures:
                        im = load_image(model.image(source))
                        pixels += im.width * im.height
                        require(pixels <= MAX_PIXELS, "preview exceeds image pixel budget")
                        textures[source] = im.convert("RGB")
                    image = textures[source]
            shading = None
            if "NORMAL" in attrs:
                inv = transpose(inverse_affine(m))
                shading = [dot(unit(zup(transform(inv, n))), light) for n in model.rows(attrs["NORMAL"])]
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
                if shading:
                    na, nb, nc = shading[a], shading[b], shading[c]
                else:
                    na = nb = nc = dot(
                        unit(cross(sub(points[b], points[a]), sub(points[c], points[a]))), light
                    )
                for y in range(top, bottom):
                    for x in range(left, end):
                        u = ((y1 - y2) * (x + 0.5 - x2) + (x2 - x1) * (y + 0.5 - y2)) / area
                        v = ((y2 - y0) * (x + 0.5 - x2) + (x0 - x2) * (y + 0.5 - y2)) / area
                        w = 1 - u - v
                        if min(u, v, w) < -1e-8:
                            continue
                        depth = z0 * u + z1 * v + z2 * w
                        j = y * SIDE + x
                        if depth <= zbuf[j]:
                            continue
                        zbuf[j] = depth
                        illumination = 0.25 + 0.75 * max(0.0, min(1.0, na * u + nb * v + nc * w))
                        texel = (255, 255, 255)
                        if image:
                            tx, ty = ((uv[a][k] * u + uv[b][k] * v + uv[c][k] * w) % 1 for k in range(2))
                            texel = image.getpixel((int(tx * image.width), int(ty * image.height)))
                        rgb = tuple(
                            round(t * (illumination * f) ** (1 / 2.2)) for t, f in zip(texel, tint)
                        )
                        out.putpixel((x + SIDE * column, y), (*rgb, 255))
    require(out.getbbox() is not None, "empty visual probe")
    return out


def compare(before, after, out, minimum=0.97, maximum=0.1):
    extent = bounds(before.extent() + after.extent())
    images = [render(model, extent) for model in (before, after)]
    for name, im in zip(("Before", "After"), images):
        im.save(out / (name + ".png"))
    views = []
    for i, label in enumerate(("front", "right", "threeQuarter")):
        both = either = error = 0
        for x in range(SIDE * i, SIDE * (i + 1)):
            for y in range(SIDE):
                a, b = (im.getpixel((x, y)) for im in images)
                either += bool(a[3] or b[3])
                if a[3] and b[3]:
                    both += 1
                    error += sum((a[c] - b[c]) ** 2 for c in range(3))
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
