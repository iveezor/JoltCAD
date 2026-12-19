"""Portable numerical probes shared by the Python and Blender processes."""

import math


class Channel:
    """Per-corner moments avoid assuming a vertex order or a specific seam split."""

    def __init__(self, size):
        self.n = 0
        self.low = [math.inf] * size
        self.high = [-math.inf] * size
        self.total = [0.0] * size
        self.squares = [0.0] * size
        self.cross = [0.0] * size

    def add(self, values, point):
        if values is None:
            return
        self.n += 1
        factor = point[0] + 0.5 * point[1] + 0.25 * point[2]
        for i, x in enumerate(values):
            self.low[i] = min(self.low[i], x)
            self.high[i] = max(self.high[i], x)
            self.total[i] += x
            self.squares[i] += x * x
            self.cross[i] += x * factor

    def result(self):
        if not self.n:
            return None
        return {
            "count": self.n,
            "min": self.low,
            "max": self.high,
            "mean": [x / self.n for x in self.total],
            "squares": [x / self.n for x in self.squares],
            "spatial": [x / self.n for x in self.cross],
        }


class MeshStats:
    def __init__(self):
        self.pos, self.normal, self.uv = Channel(3), Channel(3), Channel(2)
        self.influences = {}
        self.weight_moments = {}
        self.slots = {}
        self.max_influences = 0
        self.weight_error = 0.0
        self.normal_error = 0.0

    def slot(self, index, count, name="", factors=None, maps=None):
        if index not in self.slots:
            self.slots[index] = {"name": name, "factors": factors, "maps": maps, "triangles": 0}
        self.slots[index]["triangles"] += count

    def add(self, point, uv, normal, weights):
        self.pos.add(point, point)
        self.uv.add(uv, point)
        self.normal.add(normal, point)
        if normal is not None:
            self.normal_error = max(self.normal_error, abs(math.sqrt(sum(x * x for x in normal)) - 1))
        if weights:
            self.weight_error = max(self.weight_error, abs(sum(weights.values()) - 1))
            self.max_influences = max(self.max_influences, sum(x > 1e-7 for x in weights.values()))
            for name, value in weights.items():
                if value > 1e-7:
                    self.influences[name] = self.influences.get(name, 0.0) + value
                    moment = self.weight_moments.setdefault(name, [0.0, 0.0, 0.0])
                    for j in range(3):
                        moment[j] += value * point[j]

    def result(self, name, slots, joints):
        return {
            "name": name,
            "triangles": self.pos.n // 3,
            "slots": slots,
            "slotData": list(self.slots.values()),
            "positions": self.pos.result(),
            "uv": self.uv.result(),
            "normals": self.normal.result(),
            "normalError": self.normal_error,
            "joints": sorted(joints),
            "influences": {k: v / self.pos.n for k, v in self.influences.items()},
            "weightMoments": {k: [x / self.pos.n for x in v] for k, v in self.weight_moments.items()},
            "maxInfluences": self.max_influences,
            "weightError": self.weight_error,
        }
