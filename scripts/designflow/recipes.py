"""Bounded native feature generators. A product owns every name it emits."""

from __future__ import annotations

import math
from dataclasses import dataclass, field

from .values import COMMAND_LIMIT, Error, Values, check_keys, digest, identifier, items, native_id, require


def fmt(x):
    require(math.isfinite(x) and abs(x) <= 1e6, "native number outside ±1e6", "number")
    s = (f"{x:.6f}" if abs(x) >= 0.00001 else f"{x:.8f}").rstrip("0").rstrip(".")
    if s in ("0", "-0"):
        return "0"
    return s.replace("-0.", "-.").removeprefix("0")


def csv(row):
    return ",".join(map(fmt, row))


def words(row):
    return " ".join(map(fmt, row))


def positive(x):
    require(x > 0, "expected a positive dimension", "range")
    return x


def mix(a, b, t):
    return tuple(x + (y - x) * t for x, y in zip(a, b))


def sample(rows, x):
    """Linear interpolation of a strictly ascending table, clamped at the ends."""
    if x <= rows[0][0]:
        return rows[0][1:]
    for a, b in zip(rows, rows[1:]):
        if x <= b[0]:
            return mix(a[1:], b[1:], (x - a[0]) / (b[0] - a[0]))
    return rows[-1][1:]


def ordered(rows):
    require(
        all(a[0] < b[0] for a, b in zip(rows, rows[1:])), "stations must be strictly increasing", "station"
    )
    return rows


def scale_field(raw, v):
    table = ordered([v.vector(pair, 2, "scalar") for pair in items(raw, 2, 128, "field")])
    require(
        table[0][0] == 0 and table[-1][0] == 1 and all(s > 0 for _, s in table),
        "scale fields need positive samples spanning 0..1",
        "field",
    )
    return lambda t: sample(table, t)[0]


def cubic(points, t):
    a, b, c, d = points
    h = 1 - t
    return tuple(
        h**3 * i + 3 * h * h * t * j + 3 * h * t * t * k + t**3 * last for i, j, k, last in zip(a, b, c, d)
    )


def path_points(args, v, dimensions):
    points = [v.vector(p, dimensions) for p in items(args["path"], 2, 512, "path")]
    steps = v.integer(args.get("steps", 0), 0, 96)
    if not steps:
        return points
    require(
        (len(points) - 1) % 3 == 0 and (len(points) - 1) // 3 * steps < 512,
        "a cubic chain needs 3n+1 controls and at most 512 output points",
        "path",
    )
    return [
        cubic(points[i : i + 4], j / steps) for i in range(0, len(points) - 1, 3) for j in range(steps)
    ] + points[-1:]


@dataclass
class Product:
    lines: list[str] = field(default_factory=list)
    materials: dict[str, str] = field(default_factory=dict)
    surface: tuple | None = None
    lights: list[str] = field(default_factory=list)
    nbytes: int = 0
    source_hash: str = ""


SHAPES = (
    "box",
    "sphere",
    "torus",
    "cylinder",
    "cone",
    "lathe",
    "leaf",
    "extrude",
    "profile",
    "curve",
    "ornament",
    "ribbon",
    "cut",
)
KINDS = SHAPES + ("material", "joint", "clip", "light")


class Builder:
    def __init__(self, name, spec, values: Values, seed, products):
        self.id, self.spec, self.v = name, spec, values
        self.seed, self.products = seed, products
        self.p = Product()

    def emit(self, line):
        self.p.nbytes += len(line) + 1
        require(self.p.nbytes <= COMMAND_LIMIT and len(self.p.lines) < 8192, "feature output limit", "limit")
        self.p.lines.append(line)

    def modify(self, name, mods):
        v = self.v
        for op in items(mods, 0, 16, "modifiers"):
            cmd, *args = items(op, 2, 6, "modifier")
            if cmd in ("at", "move", "rotate", "scale"):
                kind = {"rotate": "angle", "scale": "scalar"}.get(cmd, "length")
                payload = words(v.vector(args, 3, kind))
            elif cmd == "shade" and len(args) == 1:
                payload = fmt(v.number(args[0], "angle"))
            elif cmd == "bevel" and len(args) in (1, 2):
                payload = fmt(positive(v.length(args[0])))
                if len(args) == 2:
                    payload += " " + str(v.integer(args[1], 1, 16))
            elif cmd in ("subdivide", "catmull") and len(args) == 1:
                payload = str(v.integer(args[0], 1, 3))
            elif cmd == "decimate" and len(args) == 1:
                payload = str(v.integer(args[0], 4, 150000))
            elif cmd == "deform" and len(args) == 2 and args[0] in ("bend", "twist"):
                payload = args[0] + " " + fmt(v.number(args[1], "angle"))
            elif cmd == "uv" and len(args) in (2, 4):
                payload = words(v.vector(args, len(args), "scalar"))
            else:
                raise Error("modifier", "unknown modifier or wrong argument count")
            self.emit(f"{cmd} {name} {payload}")

    def shape(self, verb, args, suffix="", *, mat=None, at=None, rot=None, mirror=None):
        spec = self.spec
        name = native_id(self.id + suffix)
        mat = identifier(mat if mat is not None else spec.get("mat", "default"))
        line = f"{verb} {name} {args}"
        if at is not None:
            line += " @" + csv(at)
        if rot is not None:
            line += " ^" + csv(rot)
        if mat != "default":
            line += " :" + mat
        self.emit(line)
        self.modify(name, spec.get("mods", []))
        names = [name]
        mirror = spec.get("mirror", "") if mirror is None else mirror
        require(mirror in ("", "x", "y", "xy"), "mirror must be x, y or xy")
        for axis in mirror:
            for src in names[:]:
                dst = native_id(src + (".X" if axis == "x" else ".Y"))
                self.emit(f"mirror {src} {dst} {axis}")
                names.append(dst)
        for key in names:
            require(key not in self.p.materials, f"duplicate result {key}")
            self.p.materials[key] = mat

    def tube(self, path, radius, sides, suffix="", **kwargs):
        items(path, 2, 512, "tube")
        self.shape("tube", f"{fmt(positive(radius))} {sides} " + " ".join(map(csv, path)), suffix, **kwargs)

    def loft(self, rings, **kwargs):
        items(rings, 2, 128, "loft stations")
        data = " ".join(fmt(h) + ":" + ":".join(map(csv, shape)) for h, shape in rings)
        self.shape("loft", data, **kwargs)

    def simple(self, kind, a):
        v = self.v
        allowed, mandatory = {
            "box": ("size bevel segments", "size"),
            "sphere": ("radius sides rings", "radius"),
            "cylinder": ("radius depth sides", "radius depth"),
            "cone": ("radius top depth sides", "radius top depth"),
            "torus": ("radius tube sides rings", "radius tube"),
            "lathe": ("stations sides", "stations"),
            "leaf": ("length width fold arc steps", "length width fold arc"),
            "extrude": ("depth outline", "depth outline"),
        }[kind]
        check_keys(a, allowed + " at rot", mandatory, kind)
        sides = v.integer(a.get("sides", 24), 3, 128)
        if kind == "box":
            payload = words(v.vector(a["size"]))
            if "bevel" in a or "segments" in a:
                bevel = v.length(a.get("bevel", 0))
                bound = min(v.vector(a["size"])) / 2
                require(
                    0 <= bevel < bound,
                    "box bevel must be less than half its smallest side",
                    "bevel",
                    max_exclusive_m=bound,
                    suggestion="reduce the bevel radius",
                )
                payload += f" {fmt(bevel)} {v.integer(a.get('segments', 3), 1, 16)}"
        elif kind in ("cylinder", "cone", "sphere", "torus"):
            payload = fmt(v.length(a["radius"]))
            for key in ("top", "depth", "tube"):
                if key in a:
                    payload += " " + fmt(v.length(a[key]))
            payload += " " + str(sides)
            if kind in ("sphere", "torus"):
                payload += " " + str(v.integer(a.get("rings", 12), 3 if kind == "torus" else 2, 96))
        elif kind == "leaf":
            payload = words(v.length(a[k]) for k in ("length", "width", "fold", "arc"))
            payload += " " + str(v.integer(a.get("steps", 16), 2, 127))
        else:
            payload = str(sides) if kind == "lathe" else fmt(v.length(a["depth"]))
            path = a["stations" if kind == "lathe" else "outline"]
            payload += " " + " ".join(csv(v.vector(p, 2)) for p in items(path, 2, 512))
        self.shape(
            kind,
            payload,
            at=v.vector(a["at"]) if "at" in a else None,
            rot=v.vector(a["rot"], 3, "angle") if "rot" in a else None,
        )

    def profile(self, a):
        v = self.v
        check_keys(a, "axis stations section round stretch bilateral at", "stations", "profile")
        axis = a.get("axis", "z")
        require(axis in ("x", "front", "z"), "expected x, front or z axis")
        stretch = positive(v.number(a.get("stretch", 1)))
        rows = []
        for raw in items(a["stations"], 2, 128):
            require(
                isinstance(raw, list) and len(raw) in (3, 5),
                "station = distance, width, height [,centerU,centerV]",
            )
            t, w, h, u, z = v.vector(raw if len(raw) == 5 else raw + [0, 0], 5)
            rows.append((t, positive(w) * 0.5, positive(h) * 0.5, u, z))
        if v.read(a.get("bilateral", False), "bool"):
            require(rows[0][0] == 0 and len(rows) <= 64, "bilateral stations start at 0 (max 64)")
            rows = [(-row[0], *row[1:]) for row in rows[:0:-1]] + rows
        ordered(rows)
        require("round" not in a or "section" not in a, "choose round or section")
        radius = v.length(a.get("round", 0))
        require(radius >= 0, "negative profile radius")
        section = [
            v.vector(p, 2, "scalar")
            for p in items(a.get("section", [[-1, -1], [1, -1], [1, 1], [-1, 1]]), 3, 96)
        ]
        rings = []
        for t, w, h, u, z in rows:
            if radius:
                r = min(radius, 0.75 * min(w, h))
                ring = [
                    (u + sx * (w - r * x), z + sy * (h - r * y))
                    for sx, sy in ((1, -1), (1, 1), (-1, 1), (-1, -1))
                    for x, y in (
                        [(1, 0), (0.29, 0.29), (0, 1)] if sx != sy else [(0, 1), (0.29, 0.29), (1, 0)]
                    )
                ]
            else:
                ring = [(u + w * x, z + h * y) for x, y in section]
            rings.append((t * stretch, ring))
        rotation = {"x": (90, 0, 90), "front": (90, 0, 0), "z": None}[axis]
        origin = v.vector(a.get("at", [0, 0, 0]))
        self.loft(rings, at=origin if any(origin) else None, rot=rotation)
        if (
            axis == "x"
            and "section" not in a
            and all(
                m[0] in ("shade", "uv")
                for patch in self.spec.get("overrides", {}).values()
                for m in patch.get("mods", [])
            )
            and not self.spec.get("mirror")
            and all(m[0] in ("shade", "uv") for m in self.spec.get("mods", []))
        ):
            self.p.surface = (rows, stretch, origin, radius)

    def curve(self, a, beads):
        v = self.v
        check_keys(
            a,
            "path edge face trim inset offset steps radius sides count field jitter "
            + ("rings form ratio angle" if beads else "duty weave"),
            "radius",
            "ornament" if beads else "curve",
        )
        attached = self.spec.get("attach")
        require(("path" in a) != ("edge" in a), "provide either a path or a profile edge")
        require(
            attached or not ({"edge", "face", "trim", "inset", "offset", "weave"} & a.keys()),
            "surface trim requires an attached profile",
        )
        face = a.get("face", "front")
        require(face in ("top", "front"), "expected top or front face")
        radius = positive(v.length(a["radius"]))
        sides = v.integer(a.get("sides", 10), 3, 64)
        if attached:
            surface = self.products[attached].surface
            require(
                surface,
                "trim needs an undeformed X profile with a rectangular or rounded section",
                "attachment",
            )
            rows, stretch, origin, rounding = surface
            offset = v.length(a.get("offset", 0))
            edge = a.get("edge")
            if edge is not None:
                require(
                    face == "front" and edge in ("top", "bottom") and "steps" not in a,
                    "expected top or bottom edge of the front face",
                )
                inset = v.length(a.get("inset", radius))
                lo, hi = v.vector(a["trim"], 2) if "trim" in a else (rows[0][0], rows[-1][0])
                require(lo < hi and inset >= 0, "invalid trim extent or inset")
                xs = [lo] + [x for x, *_ in rows if lo < x < hi] + [hi]
                path = []
                for x in xs:
                    w, h, yc, zc = sample(rows, x)
                    path.append((x, zc + (1 if edge == "top" else -1) * (h - inset)))
            else:
                require(not ({"trim", "inset"} & a.keys()), "trim and inset need an edge")
                path = path_points(a, v, 2)
                if not a.get("steps"):
                    # A straight segment over a bent support must cross each actual
                    # profile station. Interpolating its endpoints alone floats trim.
                    split = [path[0]]
                    for p, q in zip(path, path[1:]):
                        if p[0] != q[0]:
                            cuts = sorted(
                                (x - p[0]) / (q[0] - p[0])
                                for x, *_ in rows
                                if min(p[0], q[0]) < x < max(p[0], q[0])
                            )
                            split.extend(mix(p, q, t) for t in cuts)
                        split.append(q)
                        require(len(split) <= 512, "too many projected path samples", "limit")
                    path = split
            cycles, amplitude, lift, phase = items(a.get("weave", [0, 0, 0, 0]), 4, 4, "weave")
            cycles = v.integer(cycles, 0, 32)
            amplitude, lift = v.length(amplitude), v.length(lift)
            phase = math.radians(v.number(phase, "angle"))
            require(not cycles or len(path) >= 8 * cycles + 1, "sample weave at least 8 times per cycle")
            points = []
            for i, (x, z) in enumerate(path):
                w, h, yc, zc = sample(rows, x)
                if face == "top":
                    w, h, yc, zc = h, w, -zc, yc
                angle = phase + cycles * math.tau * i / (len(path) - 1)
                z += amplitude * math.sin(angle)
                require(
                    rows[0][0] - 1e-9 <= x <= rows[-1][0] + 1e-9 and abs(z - zc) <= h + 1e-9,
                    "path leaves the parent profile",
                    "attachment",
                    station_m=[x, z],
                )
                r = min(rounding, 0.75 * min(w, h))
                d = max(0, abs(z - zc) - h + r)
                correction = max(0.29 * d / 0.71, r - (r - d) * 0.71 / 0.29) if r else 0
                y = yc - w + correction - offset - lift * math.cos(angle)
                y, z = (z, -y) if face == "top" else (y, z)
                points.append((origin[0] + x * stretch, origin[1] + y, origin[2] + z))
        else:
            points = path_points(a, v, 3)
        total = v.integer(a.get("count", 1), 1, 128)
        if not beads and total == 1:
            require(not ({"field", "jitter", "duty"} & a.keys()), "set count > 1 for stitches")
            self.tube(points, radius, sides)
            return
        factors = scale_field(a.get("field", [[0, 1], [1, 1]]), v)
        variation = v.number(a.get("jitter", 0))
        duty = v.number(a.get("duty", 0.65))
        require(0 <= variation < 1 and 0 < duty <= 1, "jitter in [0,1), duty in (0,1]")
        lengths = [0.0]
        for p, q in zip(points, points[1:]):
            lengths.append(lengths[-1] + positive(math.dist(p, q)))
        rows = [(s / lengths[-1], *p) for s, p in zip(lengths, points)]
        for i in range(total):
            t = (i / (total - 1) if total > 1 else 0.5) if beads else (i + 0.5) / total
            noise = int(digest([self.seed, self.id, i])[:12], 16) / 2**47 - 1
            r = radius * factors(t) * (1 + noise * variation)
            if beads:
                form = a.get("form", "bead")
                require(form in ("bead", "lozenge"), "unknown ornament form")
                if form == "lozenge":
                    ratio = positive(v.number(a.get("ratio", 2)))
                    angle = v.number(a.get("angle", 0), "angle")
                    rot = (90, -angle, 0)
                    if face == "top":
                        prev = sample(rows, max(0, t - 0.001))
                        following = sample(rows, min(1, t + 0.001))
                        pitch = math.degrees(math.atan2(prev[2] - following[2], following[0] - prev[0]))
                        rot = (0, pitch, angle)
                    ring = [(-r * ratio, 0), (0, -r), (r * ratio, 0), (0, r)]
                    self.loft(
                        [(-r * 0.38, ring), (r * 0.38, [(x * 0.13, y * 0.12) for x, y in ring])],
                        suffix=f".{i}",
                        at=sample(rows, t),
                        rot=rot,
                    )
                else:
                    require("ratio" not in a and "angle" not in a, "ratio and angle require lozenge")
                    rings = v.integer(a.get("rings", 6), 2, 32)
                    self.shape("sphere", f"{fmt(r)} {sides} {rings}", f".{i}", at=sample(rows, t))
            else:
                lo, hi = t - duty * 0.5 / total, t + duty * 0.5 / total
                path = [sample(rows, lo)] + [p[1:] for p in rows if lo < p[0] < hi] + [sample(rows, hi)]
                self.tube(path, r, sides, f".{i}")

    def ribbon(self, a):
        """Sweep a creased cross section in the chord frame of a planar cubic."""
        v = self.v
        check_keys(
            a,
            "path width depth steps field depth_field section stretch vein hatch y",
            "path width depth",
            "ribbon",
        )
        stretch = positive(v.number(a.get("stretch", 1)))
        path = [(x * stretch, z) for x, z in [v.vector(p, 2) for p in items(a["path"], 4, 4, "ribbon path")]]
        w, d = positive(v.length(a["width"])) / 2, positive(v.length(a["depth"])) / 2
        center_y = v.length(a.get("y", 0))
        steps = v.integer(a.get("steps", 16), 3, 96)
        shape = scale_field(a.get("field", [[0, 1], [1, 1]]), v)
        depth = scale_field(a.get("depth_field", a.get("field", [[0, 1], [1, 1]])), v)
        section = ordered(
            [
                v.vector(p, 2, "scalar")
                for p in items(
                    a.get(
                        "section",
                        [
                            [-1, 0.07],
                            [-0.87, 0.32],
                            [-0.23, 0.74],
                            [0, 1],
                            [0.23, 0.74],
                            [0.87, 0.32],
                            [1, 0.07],
                        ],
                    ),
                    3,
                    48,
                )
            ]
        )
        require(
            section[0][0] == -1 and section[-1][0] == 1 and all(y > 0 for _, y in section),
            "ribbon needs a positive half section from -1 to 1",
        )
        x0, z0 = path[0]
        theta = math.atan2(path[-1][0] - x0, path[-1][1] - z0)
        sn, cs = math.sin(theta), math.cos(theta)
        stations = []
        rings = []
        for i in range(steps + 1):
            t = i / steps
            x, z = cubic(path, t)
            dx, dz = (b - a for a, b in zip(cubic(path, max(0, t - 0.001)), cubic(path, min(1, t + 0.001))))
            cosine = (dx * sn + dz * cs) / positive(math.hypot(dx, dz))
            require(cosine > 0.18, "ribbon reverses in its chord frame", "path", station=i)
            h = (x - x0) * sn + (z - z0) * cs
            center = (x - x0) * cs - (z - z0) * sn
            width = w * shape(t) / cosine
            height = d * depth(t)
            stations.append((t, x, z, width, height))
            rings.append(
                (
                    h,
                    [
                        (center + u * width, sign * p * height)
                        for sign in (-1, 1)
                        for u, p in (section if sign == -1 else section[::-1])
                    ],
                )
            )
        self.loft(rings, at=(x0, center_y, z0), rot=(0, math.degrees(theta), 0))
        for adorn in ("vein", "hatch"):
            if adorn not in a:
                continue
            opts = a[adorn]
            check_keys(
                opts, "radius mat sides both" + (" count" if adorn == "hatch" else ""), "radius mat", adorn
            )
            radius = positive(v.length(opts["radius"]))
            sides = v.integer(opts.get("sides", 6), 3, 24)
            mirror = self.spec.get("mirror", "")
            if v.read(opts.get("both", False), "bool") and "y" not in mirror:
                require(not center_y, "both faces requires a ribbon centered on Y")
                mirror += "y"

            def pen(t, u):
                x, z, width, height = sample(stations, t)
                return (x + cs * u * width, center_y - sample(section, u)[0] * height, z - sn * u * width)

            if adorn == "vein":
                self.tube(
                    [pen(0.08 + 0.85 * i / steps, 0) for i in range(steps + 1)],
                    radius,
                    sides,
                    ".V",
                    mat=opts["mat"],
                    mirror=mirror,
                )
            else:
                n = v.integer(opts.get("count", 6), 1, 16)
                for i in range(n):
                    for sign, code in ((1, "A"), (-1, "B")):
                        points = [
                            pen(0.16 + 0.53 * i / n + 0.23 * j / 5, sign * (0.11 + 0.77 * j / 5))
                            for j in range(6)
                        ]
                        self.tube(points, radius, sides, f".{code}{i}", mat=opts["mat"], mirror=mirror)

    def cut(self, a):
        """Diamond or oval sections with indexed facet colours, built as sealed collets."""
        v = self.v
        check_keys(a, "at size rings sides palette shape", "at size rings palette", "cut")
        cx, cy, cz = v.vector(a["at"])
        width, height = (positive(q) / 2 for q in v.vector(a["size"], 2))
        n = v.integer(a.get("sides", 12), 4, 32)
        palette = [identifier(c) for c in items(a["palette"], 1, 12)]
        shape = a.get("shape", "kite")
        require(shape in ("kite", "oval"), "cut shape must be kite or oval")
        tiers = []
        prev = 0
        for row in items(a["rings"], 2, 8, "cut rings"):
            h, scale, twist = items(row, 3, 3)
            h, scale, twist = v.length(h), positive(v.number(scale)), v.number(twist, "angle")
            require(h > prev, "cut tiers must rise above the setting", "station")
            prev = h
            tier = []
            for i in range(n):
                angle = math.tau * i / n + math.radians(twist)
                x, z = math.cos(angle), math.sin(angle)
                r = scale / (abs(x) + abs(z)) if shape == "kite" else scale
                tier.append((cx + width * x * r, cy - h, cz + height * z * r))
            tiers.append(tier)
        groups = [[] for _ in palette]
        for level, ring in enumerate(tiers):
            for i, p in enumerate(ring):
                j = (i + 1) % n
                if level + 1 < len(tiers):
                    upper = tiers[level + 1]
                    triangles = [(p, ring[j], upper[i]), (ring[j], upper[j], upper[i])]
                else:
                    triangles = [(p, ring[j], (cx, cy - prev * 1.04, cz))]
                for k, tri in enumerate(triangles):
                    # Brighter inner bands with alternating neighbouring tones.
                    band = min(
                        len(groups) - 1,
                        round((level + ((i * 3 + k * 2 + level) % 7) / 6) * (len(groups) - 1) / len(tiers)),
                    )
                    groups[band].append(tri)
        for j, tris in enumerate(groups):
            if not tris:
                continue
            points, faces = [], []
            for i, tri in enumerate(tris):
                center = tuple(sum(t) / 3 for t in zip(*tri))
                p = i * 4
                # A narrow kerf leaves each tetrahedron a separate closed solid.
                corners = [mix(c, center, 0.0018) for c in tri] + [(cx, cy - 0.000001 * i, cz)]
                points.extend(csv((*c, *uv)) for c, uv in zip(corners, ((0, 0), (1, 0), (1, 1), (0, 1))))
                faces.extend(csv([p + k for k in f]) for f in ((0, 1, 2), (1, 0, 3), (2, 1, 3), (0, 2, 3)))
            self.shape("mesh", " ".join(points) + " / " + " ".join(faces), f".{j}", mat=palette[j])

    def light(self, name, a):
        check_keys(a, "at color range power", "at color range", "light")
        at = words(self.v.vector(a["at"]))
        color = self.v.read(a["color"], "color")
        radius = fmt(positive(self.v.length(a["range"])))
        power = fmt(self.v.number(a.get("power", 1)))
        self.emit(f"light {name} {at} {color} {radius} {power}")
        self.p.lights.append(name)

    def build(self, kind, a):
        spec, name, v = self.spec, self.id, self.v
        if kind == "material":
            check_keys(a, "color metal rough", "color", "material")
            color = v.read(a["color"], "color")
            self.emit(
                f"mat {name} {color} {words([v.number(a.get('metal', 0)), v.number(a.get('rough', 0.48))])}"
            )
        elif kind == "joint":
            check_keys(a, "origin parent", "origin", "joint")
            parent = identifier(a["parent"]) if "parent" in a else "-"
            self.emit(f"joint {name} {parent} " + words(v.vector(a["origin"])))
        elif kind == "clip":
            check_keys(a, "duration loop tracks", "duration tracks", "clip")
            duration = positive(v.number(a["duration"], "time"))
            loop = "loop" if v.read(a.get("loop", True), "bool") else "once"
            self.emit(f"clip {name} {fmt(duration)} {loop}")
            require(isinstance(a["tracks"], dict) and 0 < len(a["tracks"]) <= 64, "expected joint tracks")
            for joint, keys in sorted(a["tracks"].items()):
                row = []
                for key in items(keys, 2, 256, "keys"):
                    require(
                        isinstance(key, list) and len(key) in (4, 7), "expected time, rotation [,translation]"
                    )
                    vals = [v.number(key[0], "time"), *v.vector(key[1:4], 3, "angle")]
                    if len(key) == 7:
                        vals.extend(v.vector(key[4:]))
                    row.append(csv(vals))
                self.emit(f"track {name} {identifier(joint)} " + " ".join(row))
        elif kind == "light":
            self.light(name, a)
        elif kind == "profile":
            self.profile(a)
        elif kind in ("curve", "ornament"):
            self.curve(a, kind == "ornament")
        elif kind == "ribbon":
            self.ribbon(a)
        elif kind == "cut":
            self.cut(a)
        else:
            self.simple(kind, a)
        for target, patch in sorted(spec.get("overrides", {}).items()):
            require(target in self.p.materials, f"missing named result {target}", "selection")
            check_keys(patch, "mat mods anchor", where="result override")
            if "mat" in patch:
                mat = identifier(patch["mat"])
                self.emit(f"paint {target} {mat}")
                self.p.materials[target] = mat
            self.modify(target, patch.get("mods", []))
        if "joint" in spec:
            for key in self.p.materials:
                self.emit(f"bind {key} {identifier(spec['joint'])}")
        if "light" in spec:
            self.light(name + ".Light", spec["light"])
        self.p.source_hash = digest(self.p.lines)
        return self.p
