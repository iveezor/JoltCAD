"""Independent checks for the specific closed, scalar-PBR GLB contract used by the fixtures."""
import html
import math
import struct
import zlib
from itertools import pairwise

from common import GATES, LIMIT, MiB, canonical, check, decode, read, save, sha
from fixtures import envelope


def png(path, size):
    """Verify bounded RGB(A) PNGs and remove ancillary chunks that can identify the renderer."""
    data = read(path, 8*MiB)
    signature = b"\x89PNG\r\n\x1a\n"
    check(data[:8] == signature, "bad PNG signature")
    at, header, body = 8, None, bytearray()
    while at+12 <= len(data):
        n, tag = struct.unpack_from(">I4s", data, at)
        end = at+12+n
        check(end <= len(data) and zlib.crc32(data[at+4:end-4]) == struct.unpack_from(">I", data, end-4)[0],
              "truncated PNG or checksum error")
        payload = data[at+8:end-4]
        if tag == b"IHDR":
            check(at == 8 and n == 13, "unexpected PNG header")
            w, h, bits, mode, compression, filt, interlace = struct.unpack(">IIBBBBB", payload)
            check([w, h] == list(size) and 0 < w <= 1024 and 0 < h <= 1024 and
                  bits == 8 and mode in (2, 6) and compression == filt == interlace == 0,
                  "unexpected image size, depth or encoding")
            header = payload
        elif tag == b"IDAT":
            body.extend(payload)
        elif tag == b"IEND":
            check(end == len(data) and not n and header and body, "unexpected PNG ending")
            break
        else:
            check(tag[0] & 32, "unknown critical PNG chunk")
        at = end
    else:
        raise ValueError("missing PNG end")
    row = w*(3 if mode == 2 else 4)+1
    codec = zlib.decompressobj()
    pixels = codec.decompress(body, h*row+1)
    check(codec.eof and not codec.unused_data and len(pixels) == h*row and
          max(pixels[::row]) <= 4, "invalid PNG data")
    def chunk(tag, value):
        return struct.pack(">I", len(value))+tag+value+struct.pack(">I", zlib.crc32(tag+value))
    return signature+chunk(b"IHDR", header)+chunk(b"IDAT", zlib.compress(pixels))+chunk(b"IEND", b"")


class GLB:
    """Reject external resources, sparse accessors and formats outside this test's export subset."""
    def __init__(self, path):
        raw = read(path, LIMIT["glb_bytes"])
        self.digest, self.size = sha(raw), len(raw)
        magic, version, length, size, tag = struct.unpack_from("<4sIII4s", raw)
        check((magic, version, length, tag) == (b"glTF", 2, len(raw), b"JSON") and size%4 == 0,
              "invalid GLB header")
        self.doc = doc = decode(raw[20:20+size])
        bsize, tag = struct.unpack_from("<I4s", raw, 20+size)
        end = 28+size
        check(tag == b"BIN\0" and bsize%4 == 0 and end+bsize == len(raw) and
              doc["asset"]["version"] == "2.0" and not doc.get("images") and len(doc["buffers"]) == 1
              and "uri" not in doc["buffers"][0] and 0 <= bsize-doc["buffers"][0]["byteLength"] < 4,
              "GLB must have one embedded buffer and no external resources")
        self.data = memoryview(raw)[end:]
        self.remaining = 64*MiB

    def array(self, index, kind, codes=(5126,)):
        a = self.doc["accessors"][index]
        v = self.doc["bufferViews"][a["bufferView"]]
        typ = a["componentType"]
        check(v["buffer"] == 0 and not a.get("sparse") and not a.get("normalized") and
              typ in codes and a["type"] == kind and 0 < a["count"] <= 3*LIMIT["triangles"],
              "unsupported accessor")
        count = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT4": 16}[kind]
        fmt = struct.Struct("<"+str(count)+{5126: "f", 5121: "B", 5123: "H", 5125: "I"}[typ])
        base, off, length = v.get("byteOffset", 0), a.get("byteOffset", 0), v["byteLength"]
        stride = v.get("byteStride", fmt.size)
        self.remaining -= a["count"]*fmt.size
        check(self.remaining >= 0 and base >= 0 and off >= 0 and fmt.size <= stride <= 252
              and off+(a["count"]-1)*stride+fmt.size <= length and base+length <= len(self.data),
              "out of range accessor")
        points = [fmt.unpack_from(self.data, base+off+i*stride) for i in range(a["count"])]
        check(typ != 5126 or all(math.isfinite(c) for p in points for c in p), "nonfinite attribute")
        return points


def matrix(node):
    if "matrix" in node:
        m = node["matrix"]
        check(len(m) == 16 and m[3::4] == [0, 0, 0, 1], "non-affine node")
        return m
    x, y, z, w = node.get("rotation", (0, 0, 0, 1))
    a, b, c = node.get("scale", (1, 1, 1))
    return [a*(1-2*(y*y+z*z)), 2*a*(x*y+z*w), 2*a*(x*z-y*w), 0,
            2*b*(x*y-z*w), b*(1-2*(x*x+z*z)), 2*b*(y*z+x*w), 0,
            2*c*(x*z+y*w), 2*c*(y*z-x*w), c*(1-2*(x*x+y*y)), 0,
            *node.get("translation", (0, 0, 0)), 1]


def bounds(node, xyz):
    m = matrix(node)
    points = [(m[0]*x+m[4]*y+m[8]*z+m[12], -m[2]*x-m[6]*y-m[10]*z-m[14],
               m[1]*x+m[5]*y+m[9]*z+m[13]) for x, y, z in xyz]
    return [[f(axis) for axis in zip(*points)] for f in (min, max)]


def check_faces(indices, uv, positions, name):
    check(len(indices)%3 == 0 and max(indices) < len(positions), f"{name}: invalid index")
    for i in range(0, len(indices), 3):
        a, b, c = indices[i:i+3]
        (u, v), (s, t), (h, k) = uv[a], uv[b], uv[c]
        check(abs((s-u)*(k-v)-(t-v)*(h-u)) > GATES["uv_area_min"], f"{name}: collapsed UV face")
        (x, y, z), (r, j, l), (m, n, p) = positions[a], positions[b], positions[c]
        ax, ay, az, bx, by, bz = r-x, j-y, l-z, m-x, n-y, p-z
        check(max(abs(ay*bz-az*by), abs(az*bx-ax*bz), abs(ax*by-ay*bx)) > 1e-12,
              f"{name}: collapsed face")


def check_material(material, sheet, name):
    slot = sheet["parts"][name]["slot"]
    rgb, metal, rough = sheet["swatches"][slot]
    pbr = material["pbrMetallicRoughness"]
    def linear(i):
        s = i/255
        return s/12.92 if s <= .04045 else ((s+.055)/1.055)**2.4
    expected = [*map(linear, bytes.fromhex(rgb)), 1, metal, rough]
    actual = [*pbr["baseColorFactor"], pbr.get("metallicFactor", 1), pbr.get("roughnessFactor", 1)]
    check(len(actual) == len(expected) and all(abs(x-y)<2e-5 for x, y in zip(expected, actual)),
          f"{name}: wrong material assignment")
    check(material.get("name", slot) == slot, f"{name}: wrong material label")


def rig_fingerprint(glb, sheet):
    doc = glb.doc
    if not sheet["rig"]:
        check(not doc.get("skins") and not doc.get("animations"), "unexpected rig or clip")
        return None, ()
    skin, = doc["skins"]
    names = [doc["nodes"][i]["name"] for i in skin["joints"]]
    inverse = glb.array(skin["inverseBindMatrices"], "MAT4")
    check(len(names) == len(inverse) == len(sheet["rig"]["joints"]) and
          set(names) == set(sheet["rig"]["joints"]), "missing bone or inverse bind matrix")
    clip, = doc["animations"]
    check(clip["name"] == "beat", "lost clip")
    tracks = {}
    for channel in clip["channels"]:
        target = channel["target"]
        name, path = doc["nodes"][target["node"]]["name"], target["path"]
        sampler = clip["samplers"][channel["sampler"]]
        times = [t for t, in glb.array(sampler["input"], "SCALAR")]
        values = glb.array(sampler["output"], "VEC4" if path == "rotation" else "VEC3")
        check(len(times) == len(values) and all(a < b for a, b in pairwise(times))
              and times[0] == 0 and abs(times[-1]-1) < 1e-5, "broken key times")
        error = math.dist(values[0], values[-1])
        if path == "rotation":
            error = min(error, math.dist(values[0], [-x for x in values[-1]]))
        check(error <= 1e-5, f"{name}: open loop")
        tracks[name+"."+path] = (times, values, sampler.get("interpolation", "LINEAR"))
    for joint in ("port", "starboard"):
        values = tracks[joint+".rotation"][1]
        check(max(math.dist(values[0], x) for x in values) > .12, "stationary wing")
    return sha(canonical([names, inverse, tracks])), names


def uv_tile(name, uv, indices, n):
    x, y = 168*(n%5), 188*(n//5)
    segments = sorted({tuple(sorted((a, b))) for i in range(0, len(indices), 3)
                       for a, b in ((indices[i], indices[i+1]), (indices[i+1], indices[i+2]),
                                    (indices[i+2], indices[i]))})
    path = " ".join(f"M{uv[a][0]*146:.2f} {uv[a][1]*146:.2f}L{uv[b][0]*146:.2f} {uv[b][1]*146:.2f}"
                    for a, b in segments)
    return (f'<g transform="translate({x+10} {y+28})"><text y="-8" font-size="12">{html.escape(name)}</text>'
            f'<path stroke="#184d54" stroke-width=".36" fill="none" d="{path}"/></g>')


def audit(path, sheet, revised=False, layout=None):
    glb = GLB(path)
    doc = glb.doc
    rig, bones = rig_fingerprint(glb, sheet)
    parts, tiles, triangles = {}, [], 0
    nodes = [node for node in doc["nodes"] if "mesh" in node]
    check(len(nodes) == len(sheet["parts"]) and {n["name"] for n in nodes} == set(sheet["parts"]),
          f"lost references or unexpected mesh names {sorted({n['name'] for n in nodes} ^ set(sheet['parts']))}")
    for node in nodes:
        name = node["name"]
        p = dict(sheet["parts"][name])
        if revised:
            p.update(sheet["edit"].get(name, {}))
        prim, = doc["meshes"][node["mesh"]]["primitives"]
        check(prim.get("mode", 4) == 4, "expected triangles")
        attr = prim["attributes"]
        pos = glb.array(attr["POSITION"], "VEC3")
        normals = glb.array(attr["NORMAL"], "VEC3")
        uv = glb.array(attr["TEXCOORD_0"], "VEC2")
        indices = [i for i, in glb.array(prim["indices"], "SCALAR", (5121, 5123, 5125))]
        triangles += len(indices)//3
        check(triangles <= LIMIT["triangles"] and len(pos) == len(normals) == len(uv),
              f"{name}: triangle budget or missing attributes")
        check_faces(indices, uv, pos, name)
        check(all(abs(x*x+y*y+z*z-1) < .002 for x, y, z in normals), f"{name}: bad normals")
        mat = doc["materials"][prim["material"]]
        check_material(mat, sheet, name)
        actual = bounds(node, pos)
        expected = envelope(p)
        if all(r%90 == 0 for r in p["rotation"]):
            check(all(abs(a-b) <= GATES["bound_tolerance_m"] for v, w in zip(actual, expected)
                      for a, b in zip(v, w)), f"{name}: wrong dimensions {actual} vs {expected}")
        weights = None
        if rig:
            check(node.get("skin") == 0, f"{name}: unbound mesh")
            joints = glb.array(attr["JOINTS_0"], "VEC4", (5121, 5123))
            values = glb.array(attr["WEIGHTS_0"], "VEC4")
            check(len(joints) == len(values) == len(pos) and
                  all(abs(sum(w)-1) < 1e-5 and min(w) >= 0 and max(j) < len(bones)
                      and bones[j[w.index(max(w))]] == p["bone"] and max(w) > .99999
                      for j, w in zip(joints, values)), f"{name}: invalid weights")
            weights = sha(canonical([joints, values]))
        parts[name] = dict(bounds=actual, geometry=sha(canonical([matrix(node), pos, normals])),
                           topology=sha(canonical(indices)), uv=sha(canonical(uv)),
                           material=sha(canonical([prim["material"], mat])), weights=weights)
        if layout:
            tiles.append(uv_tile(name, uv, indices, len(tiles)))
    if layout:
        save(layout, f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 840 {188*math.ceil(len(tiles)/5)}">'
             '<rect width="100%" height="100%" fill="white"/>'+"".join(tiles)+'</svg>')
    return dict(sha256=glb.digest, bytes=glb.size, triangles=triangles, meshes=len(parts),
                rig=rig, material_labels=all(m.get("name") for m in doc["materials"]), parts=parts)


def revision(before, after, sheet):
    original = before["parts"]
    edited = after["parts"]
    changed = {k for k in original.keys() & edited.keys() if original[k]["geometry"] != edited[k]["geometry"]}
    issues = {field: sorted(k for k in original.keys() & edited.keys() if original[k][field] != edited[k][field])
              for field in ("topology", "uv", "material", "weights")}
    issues.update(lost_references=sorted(original.keys() ^ edited.keys()),
                  unintended_changes=sorted(changed-sheet["edit"].keys()),
                  missing_edits=sorted(sheet["edit"].keys()-changed),
                  changed_rig=before["rig"] != after["rig"])
    return dict(changed=sorted(changed), protected=len(original)-len(sheet["edit"]),
                passed=not any(issues.values()), **issues)
