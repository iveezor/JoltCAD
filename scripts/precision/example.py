"""A fully constrained two-eye link. All dimensions are millimetres."""

LINK = {
    "name": "MountingLink", "unit": "mm", "tolerance": .0001,
    "parameters": {"pitch": 32, "outer": 8, "bore": 3, "thickness": 6},
    "sketches": {"outline": {
        "points": {"l": [0, 0], "r": [32, 0], "a": [0, -8], "b": [32, -8],
                   "c": [32, 8], "d": [0, 8]},
        "curves": {"south": ["line", "a", "b"], "east": ["arc", "b", "r", "c", "ccw"],
                   "north": ["line", "c", "d"], "west": ["arc", "d", "l", "a", "ccw"],
                   "leftEye": ["circle", "l", 3], "rightEye": ["circle", "r", 3]},
        "constraints": {
            "datum": ["fix", "l"], "level": ["y", "r", 0], "spacing": ["distance", "l", "r", "$pitch"],
            "left": ["radius", "west", "$outer"], "right": ["radius", "east", "$outer"],
            "se": ["tangent", "south", "east"], "ne": ["tangent", "north", "east"],
            "sw": ["tangent", "south", "west"], "nw": ["tangent", "north", "west"],
            "drillL": ["radius", "leftEye", "$bore"], "drillR": ["radius", "rightEye", "$bore"]},
        "loops": [["south", "east", "north", "west"], ["leftEye"], ["rightEye"]]}},
    "parts": {"Link": {"density_kg_m3": 2700, "features": [
        {"id": "web", "type": "pad", "sketch": "outline", "depth": "$thickness"},
        {"id": "deburr", "type": "chamfer", "distance": .35,
         "edges": [["web.end", "web.side.leftEye"], ["web.end", "web.side.rightEye"]]}]}},
    "measurements": {
        "section": {"type": "section", "instance": "Link", "at": [0, 0, 1], "normal": [0, 0, 1]},
        "wall": {"type": "wall", "instance": "Link"},
        "clearance": {"type": "distance", "instance": "Link", "point": [0, 0, 2]},
        "draft": {"type": "draft", "instance": "Link", "axis": [0, 0, 1]}}
}
