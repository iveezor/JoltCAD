"""Read native placement and attachment metadata unavailable in a skinned GLB."""

import json
import re

from .common import query, require, vector

PART = re.compile(
    r"([A-Za-z0-9_.-]+) :([^ ]+) (\d+) tris @(\[[^]]+\]) \^(\[[^]]+\]) "
    r"scale=(\[[^]]+\]) min=(\[[^]]+\]) max=(\[[^]]+\])"
)
SOCKET = re.compile(r"([A-Za-z0-9_.-]+):([A-Za-z0-9_.-]+)@(\[[^]]+\])")


def inspect(binary, scene, names, sockets=False):
    result = {}
    require(len(names) <= 4096, "narrow delivery to at most 4096 native objects")
    for name, response in zip(names, query(binary, scene, ["inspect " + k for k in names])):
        match = PART.fullmatch(response)
        require(match and match[1] == name, "invalid native part response: " + response[:100])
        vals = [list(vector(json.loads(match[i]))) for i in range(4, 9)]
        result[name] = {
            "material": match[2],
            "triangles": int(match[3]),
            "pivot": vals[0],
            "rotation": vals[1],
            "scale": vals[2],
            "bounds": vals[3:],
        }
    if sockets:
        for name, response in zip(names, query(binary, scene, ["sockets " + k for k in names])):
            result[name]["sockets"] = [
                {"name": socket, "kind": kind, "position": list(vector(json.loads(p)))}
                for socket, kind, p in SOCKET.findall(response)
            ]
    return result
