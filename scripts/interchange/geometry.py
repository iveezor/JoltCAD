"""Small, dependency-free transform helpers. Matrices are row-major, points are columns."""

from __future__ import annotations

import math
from .common import require, vector, finite

IDENTITY = (1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0)
Z_UP = (1.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0)


def add(a, b):
    return tuple(x + y for x, y in zip(a, b))


def sub(a, b):
    return tuple(x - y for x, y in zip(a, b))


def mul(v, f):
    return tuple(x * f for x in v)


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def length(v):
    return math.sqrt(dot(v, v))


def unit(v):
    r = length(v)
    require(r > 1e-20 and math.isfinite(r), "zero or invalid vector")
    return mul(v, 1 / r)


def cross(a, b):
    x, y, z = a
    u, v, w = b
    return (y * w - z * v, z * u - x * w, x * v - y * u)


def zup(v):
    x, y, z = v
    return (x, -z, y)


def yup(v):
    x, y, z = v
    return (x, z, -y)


def transpose(m):
    return tuple(m[i + j * 4] for i in range(4) for j in range(4))


def product(a, b):
    return tuple(sum(a[4 * i + k] * b[4 * k + j] for k in range(4)) for i in range(4) for j in range(4))


def basis(m):
    return product(product(Z_UP, m), transpose(Z_UP))


def transform(m, p):
    x, y, z = p
    return (
        m[0] * x + m[1] * y + m[2] * z + m[3],
        m[4] * x + m[5] * y + m[6] * z + m[7],
        m[8] * x + m[9] * y + m[10] * z + m[11],
    )


def inverse_affine(m):
    a, b, c = m[:3], m[4:7], m[8:11]
    det = dot(a, cross(b, c))
    require(abs(det) > 1e-25, "singular transform")
    rows = list(zip(*(mul(v, 1 / det) for v in (cross(b, c), cross(c, a), cross(a, b)))))
    t = m[3:12:4]
    return tuple(x for row in rows for x in (*row, -dot(row, t))) + (0.0, 0.0, 0.0, 1.0)


def trs(t=(0.0, 0.0, 0.0), q=(0.0, 0.0, 0.0, 1.0), s=(1.0, 1.0, 1.0)):
    tx, ty, tz = vector(t)
    sx, sy, sz = vector(s)
    x, y, z, w = unit(vector(q, 4))
    return (
        (1 - 2 * (y * y + z * z)) * sx,
        2 * (x * y - z * w) * sy,
        2 * (x * z + y * w) * sz,
        tx,
        2 * (x * y + z * w) * sx,
        (1 - 2 * (x * x + z * z)) * sy,
        2 * (y * z - x * w) * sz,
        ty,
        2 * (x * z - y * w) * sx,
        2 * (y * z + x * w) * sy,
        (1 - 2 * (x * x + y * y)) * sz,
        tz,
        0.0,
        0.0,
        0.0,
        1.0,
    )


def matrix(node):
    if "matrix" in node:
        require(not any(k in node for k in ("translation", "rotation", "scale")), "both matrix and TRS")
        m = transpose(vector(node["matrix"], 16))
        require(m[12:] == (0, 0, 0, 1), "expected affine matrix")
        return m
    return trs(
        node.get("translation", (0, 0, 0)),
        node.get("rotation", (0, 0, 0, 1)),
        node.get("scale", (1, 1, 1)),
    )


def decompose(m):
    """Return native extrinsic XYZ angles and one signed scale for a reflection."""
    a, b, c = (m[i:12:4] for i in range(3))
    s = [length(a), length(b), length(c)]
    if min(s) < 1e-5:
        return None
    if dot(a, cross(b, c)) < 0:
        s[0] = -s[0]
    a, b, c = (mul(v, 1 / t) for v, t in zip((a, b, c), s))
    if max(abs(dot(a, b)), abs(dot(a, c)), abs(dot(b, c))) > 1e-5:
        return None
    h = math.hypot(a[0], a[1])
    if h > 1e-7:
        rx, rz = math.atan2(b[2], c[2]), math.atan2(a[1], a[0])
    else:
        rx, rz = math.atan2(-c[1], b[1]), 0
    angles = tuple(math.degrees(v) for v in (rx, math.atan2(-a[2], h), rz))
    return m[3:12:4], angles, tuple(s)


def slerp(a, b, t):
    d = dot(a, b)
    if d < 0:
        b, d = mul(b, -1), -d
    if d > 0.9995:
        return unit(add(mul(a, 1 - t), mul(b, t)))
    angle = math.acos(d)
    return mul(add(mul(a, math.sin((1 - t) * angle)), mul(b, math.sin(t * angle))), 1 / math.sin(angle))


def bounds(points):
    low, high = [math.inf] * 3, [-math.inf] * 3
    for p in points:
        for i in range(3):
            value = finite(p[i])
            if value < low[i]:
                low[i] = value
            if value > high[i]:
                high[i] = value
    require(low[0] <= high[0], "no points in bounds")
    return [low, high]


def distance(a, b):
    return max((abs(x - y) for x, y in zip(a, b)), default=0.0)


def flatten(rows):
    return [x for row in rows for x in row]
