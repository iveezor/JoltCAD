"""Named planar sketches. Solve local metric equations, then construct analytic OCCT edges."""
from math import atan2, cos, hypot, sin, tau

import cadquery as cq
import numpy as np
from scipy.optimize import least_squares

from .common import Rejected, array, direction, fields, require, table

# Extra equations are allowed. Rank, rather than equation count, determines local mobility.
ARITY = {"fix": (1, 3), "x": (2,), "y": (2,), "horizontal": (1,), "vertical": (1,),
         "distance": (3,), "coincident": (2,), "radius": (2,), "parallel": (2,),
         "perpendicular": (2,), "symmetry": (3,), "tangent": (2, 3)}


def plane_of(data, units):
    fields(data, "origin xdir normal")
    normal = direction(data.get("normal", [0, 0, 1]))
    xdir = direction(data.get("xdir", [1, 0, 0]))
    require(np.linalg.norm(np.cross(xdir, normal)) > 1e-9, "xdir parallel to sketch normal")
    return cq.Plane(units.xyz(data.get("origin", [0, 0, 0])), xdir, normal)


def norm(v):
    return hypot(v[0], v[1])


def cross(a, b):
    return a[0] * b[1] - a[1] * b[0]


class Sketch:
    def __init__(self, data, units):
        fields(data, "plane points curves constraints loops", "points curves")
        self.plane = plane_of(data.get("plane", {}), units)
        self.units = units
        points = table(data["points"], "points", 48)
        require(points, "sketch needs points")
        self.index = {k: i * 2 for i, k in enumerate(points)}
        x = [units.length(v) for pt in points.values() for v in array(pt, "point", 2, 2)]
        self.curves = table(data["curves"], "curves", 64)
        self.circle_index = {}
        self.arcs = []
        for key, curve in self.curves.items():
            array(curve, f"curve {key}", 3, 5)
            kind, *args = curve
            if kind == "circle":
                require(len(args) == 2, "circle needs center and initial radius")
                self.circle_index[key] = len(x)
                x.append(units.size(args.pop()))
            elif kind == "arc":
                require(len(args) == 4 and args.pop() in ("ccw", "cw"),
                        "arc needs start, center, end, ccw|cw")
                self.arcs.append(key)
            else:
                require(kind == "line" and len(args) == 2, f"expected line, arc or circle for {key}")
            require(all(i in points for i in args), f"unknown point on curve {key}")
        self.seed = np.array(x)
        self.constraints = table(data.get("constraints", {}), "constraints", 80)
        for key, rule in self.constraints.items():
            array(rule, f"constraint {key}", 2, 4)
            require(len(rule) - 1 in ARITY.get(rule[0], ()), f"unknown constraint or wrong arguments for {key}")
            self.equations(rule, self.seed)
        self.loops = array(data.get("loops", []), "loops", 0, 32)
        used = set()
        for loop in self.loops:
            for curve in array(loop, "loop", 1, 64):
                require(curve in self.curves and curve not in used, f"unknown or reused loop curve {curve}")
                used.add(curve)

    def point(self, key, x):
        require(key in self.index, f"unknown point {key}")
        i = self.index[key]
        return x[i:i + 2]

    def line(self, key, x):
        curve = self.curves.get(key)
        require(curve and curve[0] == "line", f"expected a line for {key}")
        return self.point(curve[2], x) - self.point(curve[1], x)

    def round(self, key, x):
        curve = self.curves.get(key)
        require(curve and curve[0] in ("arc", "circle"), f"expected an arc or circle for {key}")
        if curve[0] == "circle":
            return self.point(curve[1], x), x[self.circle_index[key]]
        center = self.point(curve[2], x)
        return center, norm(self.point(curve[1], x) - center)

    def equations(self, rule, x):
        kind, a, *rest = rule
        p = lambda k: self.point(k, x)
        vec = lambda k: self.line(k, x)
        if kind == "fix":
            target = self.point(a, self.seed) if not rest else [self.units.length(v) for v in rest]
            return p(a) - target
        if kind in ("x", "y"):
            return [p(a)[int(kind == "y")] - self.units.length(rest[0])]
        if kind in ("horizontal", "vertical"):
            return [vec(a)[int(kind == "horizontal")]]
        b = rest[0]
        if kind == "coincident":
            return p(a) - p(b)
        if kind == "distance":
            return [norm(p(a) - p(b)) - self.units.size(rest[1])]
        if kind == "radius":
            return [self.round(a, x)[1] - self.units.size(b)]
        if kind in ("parallel", "perpendicular"):
            u, v = vec(a), vec(b)
            return [(cross(u, v) if kind == "parallel" else u @ v) / max(norm(u), norm(v), 1e-12)]
        if kind == "symmetry":
            axis = rest[1]
            u = vec(axis)
            u /= max(norm(u), 1e-12)
            return [cross((p(a) + p(b)) / 2 - p(self.curves[axis][1]), u), (p(a) - p(b)) @ u]
        # Tangency is to supporting curves. A shared endpoint makes the perpendicular
        # radius equation regular even at a tangent join (distance alone is singular).
        require(a in self.curves and b in self.curves, "unknown tangent curve")
        if self.curves[b][0] == "line":
            a, b = b, a
        center, r = self.round(b, x)
        if self.curves[a][0] == "line":
            require(len(rest) == 1, "line tangency takes two curves")
            _, start, end = self.curves[a]
            u = vec(a)
            u /= max(norm(u), 1e-12)
            if b in self.arcs:
                for point in (start, end):
                    if point in self.curves[b][1:4:2]:
                        return [(center - p(point)) @ u]
            return [abs(cross(center - p(start), u)) - r]
        c, s = self.round(a, x)
        mode = rest[1] if len(rest) == 2 else "external"
        require(mode in ("external", "internal"), "tangent mode must be internal or external")
        return [norm(center - c) - (r + s if mode == "external" else abs(r - s))]

    def residuals(self, x, keys):
        for key in self.arcs:
            c, r = self.round(key, x)
            yield f"arc:{key}", [norm(self.point(self.curves[key][3], x) - c) - r]
        for key in keys:
            yield key, self.equations(self.constraints[key], x)

    def fit(self, keys):
        def residual(x):
            return np.array([v for _, values in self.residuals(x, keys) for v in values])
        if not len(residual(self.seed)):
            return self.seed, np.zeros((0, len(self.seed))), 0.
        lower = np.full_like(self.seed, -1e6)
        for i in self.circle_index.values():
            lower[i] = self.units.tol
        result = least_squares(residual, self.seed, bounds=(lower, 1e6), jac="3-point",
                               xtol=1e-14, gtol=1e-13, ftol=1e-14, max_nfev=240)
        return result.x, result.jac, float(np.max(np.abs(result.fun)))

    def solve(self):
        keys = list(self.constraints)
        x, jac, error = self.fit(keys)
        rank = int(np.linalg.matrix_rank(jac, tol=1e-7)) if jac.size else 0
        residuals = {k: float(max(abs(v) for v in row)) for k, row in self.residuals(x, keys)}
        if error > self.units.tol:
            # Delete any rule whose removal still leaves a failing system. Keep the
            # arc identities in every trial. This finds one local irreducible set.
            conflict = keys.copy()
            for key in keys:
                trial = [k for k in conflict if k != key]
                if self.fit(trial)[2] > self.units.tol:
                    conflict.remove(key)
            raise Rejected("sketch did not converge within tolerance", conflicts=conflict,
                           residuals_mm=residuals, max_residual_mm=error, rank=rank,
                           dof=len(x) - rank, linearization="inconsistent local fit")
        self.x = x
        for k, curve in self.curves.items():
            if curve[0] == "line":
                require(norm(self.line(k, x)) > self.units.tol, f"collapsed line {k}")
            else:
                require(self.round(k, x)[1] > self.units.tol, f"collapsed radius {k}")
        return {"dof": len(x) - rank, "rank": rank, "equations": len(jac),
                "max_residual_mm": error, "residuals_mm": residuals,
                "points_mm": {k: self.point(k, x).tolist() for k in self.index},
                "radii_mm": {k: float(self.round(k, x)[1]) for k in [*self.circle_index, *self.arcs]},
                "plane": {"origin_mm": self.plane.origin.toTuple(), "normal": self.plane.zDir.toTuple(),
                          "xdir": self.plane.xDir.toTuple()}}

    def edge(self, key):
        kind, *args = self.curves[key]
        world = lambda pt: self.plane.toWorldCoords(tuple(pt))
        p = lambda k: self.point(k, self.x)
        if kind == "line":
            return cq.Edge.makeLine(world(p(args[0])), world(p(args[1])))
        center, radius = self.round(key, self.x)
        if kind == "circle":
            return cq.Edge.makeCircle(radius, world(center), self.plane.zDir)
        a, b = p(args[0]), p(args[2])
        require(norm(b - a) > self.units.tol, f"arc {key} has identical endpoints")
        start, end = [atan2(*reversed(pt - center)) for pt in (a, b)]
        sweep = (end - start) % tau
        mid = start + (sweep if args[3] == "ccw" else sweep - tau) / 2
        point = center + radius * np.array([cos(mid), sin(mid)])
        return cq.Edge.makeThreePointArc(world(a), world(point), world(b))

    def profile(self):
        require(self.loops, "pad or revolve requires closed sketch loops, outside first")
        wires, sources = [], {}
        for loop in self.loops:
            edges = [self.edge(k) for k in loop]
            wire = cq.Wire.assembleEdges(edges)
            require(wire.IsClosed() and len(wire.Edges()) == len(edges), "open or disconnected sketch loop")
            wires.append(wire)
            sources.update(zip(loop, edges))
        face = cq.Face.makeFromWires(wires[0], wires[1:])
        require(face.isValid() and len(face.Edges()) == len(sources) and face.Area() > self.units.tol**2,
                "invalid sketch face, check holes and crossing loops")
        # Wire assembly can replace vertices and edges. Recover source IDs by
        # matching the actual trimmed analytic edges, independent of wire order.
        origin = {}
        for edge in face.Edges():
            hits = [k for k, e in sources.items() if e.geomType() == edge.geomType()
                    and (e.Center() - edge.Center()).Length <= self.units.tol
                    and abs(e.Length() - edge.Length()) <= self.units.tol]
            require(len(hits) == 1, "ambiguous profile edge origin")
            origin[edge] = hits[0]
        return face, origin


def solve(doc, units):
    sketches, reports = {}, {}
    for key, data in table(doc.get("sketches", {}), "sketches", 32).items():
        try:
            sketches[key] = Sketch(data, units)
            reports[key] = sketches[key].solve()
        except Rejected as exc:
            exc.details["sketch"] = key
            raise
    return sketches, reports
