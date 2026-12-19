"""Translate a glTF skin into native named joints, rigid binds and sampled local tracks."""

from __future__ import annotations

from bisect import bisect_right
from collections import defaultdict
import math
from statistics import median

from .common import require, xyz, number
from .geometry import (
    IDENTITY,
    add,
    basis,
    decompose,
    distance,
    dot,
    inverse_affine,
    length,
    matrix,
    mul,
    product,
    slerp,
    sub,
    transform,
    trs,
    zup,
)


def sample(path, times, values, t):
    i = bisect_right(times, t)
    if i == 0 or i == len(times):
        return values[0 if i == 0 else -1]
    f = (t - times[i - 1]) / (times[i] - times[i - 1])
    a, b = values[i - 1], values[i]
    return slerp(a, b, f) if path == "rotation" else add(mul(a, 1 - f), mul(b, f))


def rotation(m):
    return tuple(0 if i in (3, 7, 11) else x for i, x in enumerate(m))


class Rig:
    def __init__(self, plan):
        self.plan = plan
        self.model = model = plan.model
        self.bindings = []
        self.names, self.positions, self.parents, self.rest = {}, {}, {}, {}
        self.joints = []
        self.active = set()
        self.brush_work = 0
        skins = model.doc.get("skins", [])
        for index, skin in enumerate(skins):
            if not all(i in model.world for i in skin["joints"]):
                plan.loss(f"skin {index}", "joints", "joints outside selected scene, kept in snapshot")
                continue
            self.rest[index] = model.skin_matrices(index)
        used = {
            model.get("nodes", i)["skin"] for i, *_ in model.parts if "skin" in model.get("nodes", i)
        }
        if not used:
            return
        require(used.issubset(self.rest), "referenced skin unavailable in the selected scene")
        self.active = {j for k in used for j in skins[k]["joints"]}
        if len(self.active) > 255:
            plan.loss("scene", "rig", "over 255 deform joints. Rest geometry only, full rig in snapshot")
            self.active.clear()
            return
        if len(used) > 1:
            plan.loss("scene", "skins", "multiple skins combined under one native skeleton")
        roots = []
        for i in model.world:
            if i not in self.active:
                continue
            m = model.world[i]
            parts = decompose(m)
            if parts is None or distance(parts[2], (1, 1, 1)) > 1e-5:
                plan.loss(
                    model.name(i), "joint scale/shear", "unsupported rest frame. Rig kept in snapshot"
                )
                self.active.clear()
                return
            self.names[i] = plan.name(model.name(i), "joint")
            p = model.parent.get(i)
            while p is not None and p not in self.active:
                p = model.parent.get(p)
            if p is None:
                roots.append(i)
            self.parents[i] = p
            self.positions[i] = zup(m[3:12:4])
            if distance(rotation(m), IDENTITY) > 1e-5:
                plan.loss(model.name(i), "rest axes", "rotations rebased to native world-aligned axes")
        self.root = roots[0] if len(roots) == 1 and length(self.positions[roots[0]]) <= 1e-7 else None
        if self.root is not None:
            for i, _, prim, *_ in model.parts:
                skin = model.get("nodes", i).get("skin")
                if skin is None:
                    continue
                for weights in self.model.influences(prim, skin):
                    if self.root in weights:
                        self.root = None
                        break
                if self.root is None:
                    break
        root_name = "-"
        if self.root is None:
            root_name = plan.name("ImportRoot", "joint")
            self.joints.append(f"joint {root_name} - 0 0 0")
            plan.loss("scene", "skeleton root", "added non-deforming root at origin")
        for i, name in self.names.items():
            parent = self.names.get(self.parents[i], root_name)
            origin = (0, 0, 0) if i == self.root else self.positions[i]
            self.joints.append(f"joint {name} {parent} {xyz(origin, ' ')}")

    def bind(self, name, index, primitive, positions, assignment=None):
        """glTF skin matrices include the mesh placement and work in world space."""
        weights = list(self.model.influences(primitive, index))
        local = list(self.model.skinned_points(index, positions, weights))
        if assignment is None:
            self.assign(name, local, weights)
        else:
            assignment[0].extend(local)
            assignment[1].extend(weights)
        return local

    def assign(self, name, local, weights):
        require(
            self.active or not self.plan.exact_weights, f"{name}: exact weights require an editable rig"
        )
        if self.active:
            bones = sorted({j for row in weights for j in row})
            if len(bones) == 1:
                self.bindings.append(f"bind {name} {self.names[bones[0]]}")
            else:
                radius = self.fit_radius(bones, local, weights)
                self.bindings.append(
                    f"skin {name} {number(radius)} " + " ".join(self.names[j] for j in bones)
                )
                if self.plan.exact_weights:
                    self.pin(name, local, weights)
                else:
                    self.plan.loss(
                        name,
                        "WEIGHTS_0",
                        f"smooth skin refit to radius {number(radius)} m. Original weights stay in snapshot",
                    )

    def pin(self, name, local, weights):
        """Paint the ordered convex combination at each welded rest coordinate.

        The native brush center and mesh vertices both parse to float32. A
        positive float64 radius below the least float32 subnormal selects only
        the exact coordinate, including all copies split across a UV seam.
        """
        from .editable import f32

        require(not self.plan.shell, f"{name}: avoid shell generation for exact smooth weights")
        unique = {}
        for position, row in zip(local, weights):
            key = f32(position)
            require(len(row) <= 4, f"{name}: more than four influences at one point")
            desired = {self.names[j]: v for j, v in row.items()}
            prev = unique.setdefault(key, desired)
            require(
                weight_error(prev, desired) <= 1e-6,
                f"{name}: split copies of the same point have different weights",
            )
        self.brush_work += len(local) * sum(len(w) for w in unique.values())
        require(
            self.brush_work <= 3_000_000, f"{name}: exact painting exceeds 3M point-brush operations"
        )
        self.plan.pinned[name] = unique
        for point, group in unique.items():
            cumulative = 0.0
            for joint, value in sorted(group.items(), key=lambda item: (-item[1], item[0])):
                cumulative += value
                self.bindings.append(
                    f"weightbrush {name} {joint} {xyz(point)} 1e-46 {number(value / cumulative)}"
                )

    def fit_radius(self, bones, positions, weights):
        """Fit the native distance-to-bone Gaussian using log weight ratios."""
        segments = defaultdict(list)
        for child, parent in self.parents.items():
            if parent is not None:
                d = sub(self.positions[child], self.positions[parent])
                if dot(d, d) > 1e-18:
                    segments[parent].append((d, 1 / dot(d, d)))
        candidates = []
        for point, weights_at_point in zip(positions, weights):
            if len(weights_at_point) < 2:
                continue
            pairs = []
            for j, w in weights_at_point.items():
                v = sub(point, self.positions[j])
                d2 = dot(v, v)
                for d, inv in segments[j]:
                    delta = sub(v, mul(d, max(0, min(1, dot(v, d) * inv))))
                    d2 = min(d2, dot(delta, delta))
                pairs.append((d2, w))
            pairs.sort()
            d0, w0 = pairs[0]
            for d, w in pairs[1:]:
                if w > 1e-7 and w0 > w * 1.001 and d > d0:
                    candidates.append(math.sqrt((d - d0) / (2 * math.log(w0 / w))))
            if len(candidates) > 1024:
                break
        if candidates:
            return max(1e-6, min(1e6, median(candidates)))
        longest = max((length(sub(p, positions[0])) for p in positions), default=0)
        return max(1e-6, min(1e6, longest / max(4, len(bones))))

    def lines(self):
        output = self.joints + self.bindings if self.active else []
        model = self.model
        for label, loop, tracks in model.animations():
            by_joint = defaultdict(dict)
            for i, path, mode, times, values in tracks:
                if i not in self.active or path not in ("rotation", "translation") or mode != "LINEAR":
                    self.plan.loss(label, f"{i}.{path}", f"{mode} channel kept only in snapshot")
                    continue
                require(path not in by_joint[i], "duplicate animation channel")
                by_joint[i][path] = (times, values)
            if not by_joint:
                continue
            name = self.plan.name(label, "clip")
            seconds = max(t[-1] for _, _, _, t, _ in tracks)
            if not 0.001 <= seconds <= 3600:
                self.plan.loss(
                    label, "clip duration", "outside native duration range, clip kept in snapshot"
                )
                continue
            output.append(f"clip {name} {number(seconds)} {'loop' if loop else 'once'}")
            total = 0
            for i, channels in by_joint.items():
                times = sorted({t for keys, _ in channels.values() for t in keys})
                total += len(times)
                require(total <= 65536, "clip exceeds 65,536 keys")
                parent = model.world.get(model.parent.get(i), IDENTITY)
                node = model.get("nodes", i)
                rest = matrix(node)
                row = ["track", name, self.names[i]]
                for t in times:
                    rot, offset = (0.0, 0.0, 0.0), (0.0, 0.0, 0.0)
                    if "rotation" in channels:
                        q = sample("rotation", *channels["rotation"], t)
                        r = product(
                            product(rotation(parent), trs(q=q)), inverse_affine(rotation(model.world[i]))
                        )
                        parts = decompose(basis(r))
                        require(parts is not None, "cannot decompose animated joint")
                        rot = parts[1]
                    if "translation" in channels:
                        p = sample("translation", *channels["translation"], t)
                        offset = zup(transform(rotation(parent), sub(p, rest[3:12:4])))
                    row.append(xyz((t, *rot, *offset)))
                output.append(" ".join(row))
        return output


def weight_error(a, b):
    return max((abs(a.get(k, 0) - b.get(k, 0)) for k in a.keys() | b.keys()), default=0.0)


def verify_pins(model, expected):
    """Check the saved engine export independently of brush execution."""
    worst = 0.0
    found = defaultdict(set)
    for i, _, prim, points, _ in model.parts:
        name = model.name(i)
        if name not in expected:
            continue
        joints = model.get("skins", model.get("nodes", i)["skin"])["joints"]
        attrs = prim["attributes"]
        ids, values = (model.rows(attrs[key]) for key in ("JOINTS_0", "WEIGHTS_0"))
        for p, indices, weights in zip(points, ids, values):
            key = zup(p)
            require(key in expected[name], f"{name}: unmatched point after weight transfer")
            actual = {model.name(joints[j]): w for j, w in zip(indices, weights) if w}
            worst = max(worst, weight_error(expected[name][key], actual))
            found[name].add(key)
    require(all(found[k] == rows.keys() for k, rows in expected.items()), "missing painted points")
    require(worst <= 1e-5, f"re-exported skin weight error {worst} exceeds 1e-5")
    return worst
