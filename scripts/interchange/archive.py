"""Portable manifests and reproducible full or content-addressed incremental ZIPs."""

from __future__ import annotations

from collections import deque
from contextlib import contextmanager, ExitStack
from pathlib import Path, PurePosixPath
import re
import stat
import struct
import tempfile
import zipfile

from .common import (
    HEX,
    MIB,
    FILE_MAX,
    JSON_MAX,
    RECIPE_MAX,
    TOTAL_MAX,
    ITEM_MAX,
    assets,
    build,
    decode,
    digest,
    directory,
    encode,
    engine,
    integer,
    portable,
    publish,
    read,
    relative,
    require,
    run,
    unused,
    write,
    write_json,
)
from .gltf import chunks, uri_path

SCHEMA = "joltcad.project.v1"
ROLES = {
    "recipe",
    "reference",
    "thumbnail",
    "map",
    "generated-map",
    "mesh",
    "shader",
    "texture",
    "effect",
    "buffer",
    "license",
    "metadata",
    "snapshot",
    "stream",
    "source",
}
EXTENSIONS = {
    ".forge",
    ".jolt",
    ".glb",
    ".gltf",
    ".png",
    ".jpg",
    ".jpeg",
    ".bin",
    ".obj",
    ".stl",
    ".ply",
    ".mtl",
    ".json",
    ".txt",
    ".md",
    ".blend",
    ".usd",
    ".usda",
    ".abc",
}


def pairs(items):
    result = {}
    for field in items:
        key, sep, value = field.partition("=")
        require(
            sep and key and value and key not in result, f"expected unique NAME=VALUE, got {field!r}"
        )
        result[portable(key)] = value
    return result


def licence(text):
    require(
        isinstance(text, str) and 0 < len(text) <= 256 and not re.search(r"[\x00-\x1f]", text),
        "expected a license identifier or short notice",
    )
    return text


def dependencies(name, raw):
    suffix = PurePosixPath(name).suffix.lower()
    refs = {}
    if suffix in (".forge", ".jolt"):
        require(len(raw) <= RECIPE_MAX, f"{name} exceeds the 4 MiB native recipe limit")
        require(
            not re.search(rb"(?i)(?:/home/|/users/|[a-z]:[\\/]users[\\/])", raw),
            f"{name} includes a machine-specific home path, remove it from the portable recipe",
        )
        refs = assets(raw)
    elif suffix in (".glb", ".gltf"):
        doc = chunks(raw)[0] if suffix == ".glb" else decode(raw)
        for array, role in (("images", "texture"), ("buffers", "buffer")):
            for item in doc.get(array, []):
                uri = item.get("uri")
                if uri and not uri.startswith("data:"):
                    refs[uri_path(uri)] = role
    elif suffix in (".obj", ".mtl"):
        from .formats import lines

        for op, values in lines(raw):
            if op == "mtllib":
                refs[" ".join(values)] = "shader"
            elif op == "map_Kd":
                require(values and not values[0].startswith("-"), "unsupported OBJ map_Kd options")
                refs[" ".join(values)] = "texture"
    elif suffix == ".json":
        obj = decode(raw)
        if obj.get("schema") == "joltcad.stream.v1":
            from .stream import dependencies as stream_dependencies

            refs = stream_dependencies(obj)
        elif obj.get("schema") == "joltcad.assembly.v1":
            refs = {section["source"]: "source" for section in obj["sections"]}
        elif obj.get("schema") == "joltcad.generated-maps.v1":
            refs = {v: "generated-map" for part in obj["assignments"] for v in part["maps"].values()}
    parent = PurePosixPath(name).parent
    return {str(parent / portable(key)): value for key, value in refs.items()}


def inventory(source, includes=(), relinks=(), license_id="NOASSERTION", licenses=(), generated=None):
    """Discover dependencies relative to the logical path, even for a relocated image."""
    links, notices = pairs(relinks), pairs(licenses)
    files, missing, origins, roles, seen = {}, [], {}, {}, {}
    generated = generated or {}
    source = Path(source)
    name = portable(source.name)
    require(
        source.suffix.lower() in (".forge", ".jolt", ".json", ".glb", ".gltf", ".obj", ".ply", ".stl"),
        "expected a recipe, assembly index or supported model",
    )
    require(name not in links, "relink a dependency, never the project entry point")
    queue = deque([(name, "recipe" if source.suffix in (".forge", ".jolt") else "source")])
    for item in includes:
        role, sep, path = item.partition("=")
        require(sep and role in ROLES, "expected --include ROLE=relative/path")
        require(path not in generated, f"generated path collision: {path}")
        queue.append((portable(path), role))
    for key, (role, _) in generated.items():
        queue.append((portable(key), role))
    total = 0
    while queue:
        entry, role = queue.popleft()
        portable(entry)
        require(role in ROLES, "invalid project asset role")
        require(
            PurePosixPath(entry).suffix.lower() in EXTENSIONS or PurePosixPath(entry).name == "LICENSE",
            f"unsupported portable asset type: {entry}",
        )
        if entry in roles:
            roles[entry].add(role)
            continue
        require(len(roles) < ITEM_MAX, "project has over 8192 files")
        roles[entry] = {role}
        previous = seen.setdefault(entry.casefold(), entry)
        require(previous == entry, f"case collision: {previous} and {entry}")
        try:
            if entry in generated:
                require(
                    entry not in links and not relative(source.parent, entry).exists(),
                    f"generated path collision: {entry}",
                )
                data = generated[entry][1]
                origin = data
            else:
                origin = Path(links[entry]) if entry in links else relative(source.parent, entry)
                data = read(origin)
        except FileNotFoundError:
            missing.append(entry)
            continue
        total += len(data)
        require(total <= TOTAL_MAX, "project exceeds 1 GiB")
        refs = dependencies(entry, data)
        require(len(refs) <= ITEM_MAX and len(queue) + len(refs) <= 4 * ITEM_MAX, "excessive references")
        queue.extend(refs.items())
        sha = digest(data)
        origins[sha] = origin
        files[entry] = {
            "sha256": sha,
            "bytes": len(data),
            "dependencies": sorted(refs),
            "license": licence(notices.get(entry, license_id)),
        }
    unknown = (set(links) | set(notices)) - set(roles)
    require(not unknown, "unknown relink or license paths: " + ", ".join(sorted(unknown)))
    for entry, item in files.items():
        item["roles"] = sorted(roles[entry])
    root = {
        "schema": SCHEMA,
        "entry": name,
        "files": files,
        "units": "meter"
        if source.suffix.lower() in (".jolt", ".forge", ".gltf", ".glb", ".json")
        else "unspecified",
        "up": "Y"
        if source.suffix.lower() in (".gltf", ".glb")
        else "Z"
        if source.suffix.lower() in (".jolt", ".forge", ".json")
        else "unspecified",
    }
    return root, origins, sorted(missing)


def bytes_at(origins, key):
    data = origins[key]
    if isinstance(data, Path):
        data = read(data)
    require(digest(data) == key, "input changed while packaging")
    return data


def validate_manifest(obj):
    require(obj["schema"] == SCHEMA, "unsupported project archive version")
    require(
        obj.get("units") in ("meter", "unspecified") and obj.get("up") in ("Z", "Y", "unspecified"),
        "unknown project units",
    )
    files = obj["files"]
    require(
        isinstance(files, dict) and 1 <= len(files) <= ITEM_MAX and obj["entry"] in files,
        "invalid archive root or item count",
    )
    folded = set()
    size = 0
    for name, info in files.items():
        key = portable(name).casefold()
        require(key not in folded, "case-insensitive duplicate archive path")
        folded.add(key)
        require(
            PurePosixPath(name).suffix.lower() in EXTENSIONS or PurePosixPath(name).name == "LICENSE",
            f"unsupported archive type: {name}",
        )
        size += integer(info["bytes"], 0, FILE_MAX)
        require(size <= TOTAL_MAX, "expanded project exceeds 1 GiB")
        require(
            HEX.fullmatch(info["sha256"]) and info["roles"] and set(info["roles"]) <= ROLES,
            "invalid file version or role",
        )
        licence(info["license"])
        require(
            isinstance(info["dependencies"], list) and all(n in files for n in info["dependencies"]),
            f"{name}: missing manifest dependency",
        )
    for key in folded:
        require(
            not any(str(parent) in folded for parent in PurePosixPath(key).parents),
            "conflicting file and directory names",
        )


def check_directory(path):
    """Bound central-directory parsing before handing untrusted bytes to zipfile."""
    info = path.lstat()
    require(
        stat.S_ISREG(info.st_mode) and 22 <= info.st_size <= TOTAL_MAX + 32 * MIB,
        "expected regular project archive up to 1 GiB",
    )
    with path.open("rb") as file:
        file.seek(-22, 2)
        sig, disk, start, count, items, size, offset, comment = struct.unpack("<4s4H2IH", file.read(22))
    require(
        (sig, disk, start, count, comment) == (b"PK\x05\x06", 0, 0, items, 0)
        and 1 <= items <= ITEM_MAX + 1
        and size <= 4 * MIB
        and offset + size + 22 == info.st_size,
        "invalid, split, excessive or commented project archive",
    )


@contextmanager
def open_archive(path):
    path = Path(path)
    check_directory(path)
    with zipfile.ZipFile(path) as z:
        seen, total = set(), 0
        for info in z.infolist():
            filename = info.filename
            require(
                filename == info.orig_filename
                and filename not in seen
                and (filename == "Manifest.json" or re.fullmatch(r"objects/[0-9a-f]{64}", filename)),
                "unexpected or duplicate archive member",
            )
            mode = info.external_attr >> 16
            require(
                not info.flag_bits & 1
                and stat.S_IFMT(mode) in (0, stat.S_IFREG)
                and info.compress_type in (zipfile.ZIP_STORED, zipfile.ZIP_DEFLATED)
                and info.file_size <= (JSON_MAX if filename == "Manifest.json" else FILE_MAX),
                "archive links, encryption or oversized members are not allowed",
            )
            seen.add(filename)
            total += info.file_size
        require(
            total <= TOTAL_MAX + JSON_MAX and "Manifest.json" in seen, "invalid expanded archive size"
        )
        envelope = decode(z.read("Manifest.json"))
        obj = envelope["project"]
        validate_manifest(obj)
        require(digest(encode(obj)) == envelope["revision"], "archive manifest revision mismatch")
        ids = {"objects/" + row["sha256"] for row in obj["files"].values()}
        require((seen - {"Manifest.json"}) <= ids, "unreferenced archive blob")
        if envelope.get("base") is None:
            require(seen == ids | {"Manifest.json"}, "full archive is missing blobs")
        else:
            require(HEX.fullmatch(envelope["base"]), "invalid base version")
        yield z, envelope


def blob(z, key):
    data = z.read("objects/" + key)
    require(digest(data) == key, f"asset version mismatch: {key}")
    return data


def put(z, name, data):
    info = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
    info.compress_type = zipfile.ZIP_DEFLATED
    info.create_system = 3
    info.external_attr = (stat.S_IFREG | 0o644) << 16
    z.writestr(info, data, compresslevel=6)


def generate(source, out, origins, obj, binary, thumbnail, bake_maps):
    require(source.suffix in (".jolt", ".forge"), "generate thumbnail/maps only from native recipes")
    files, key = obj["files"], obj["entry"]
    source_data = bytes_at(origins, files[key]["sha256"])
    deps = {name: bytes_at(origins, files[name]["sha256"]) for name in assets(source_data)}
    exe = engine(binary)
    result = {}
    with tempfile.TemporaryDirectory(dir=out.parent) as tmp:
        stage = Path(tmp)
        work = stage / "Source"
        work.mkdir()
        project, _ = build(work, exe, source_data, deps)
        if thumbnail:
            dest = stage / "Thumbnail.png"
            run([exe, "render", project, dest, 320, 256, 32, 25], stage)
            result["Generated/Thumbnail.png"] = ("thumbnail", read(dest))
        if bake_maps:
            dest = stage / "Prepared"
            run([exe, "studio", project, dest], stage)
            generated = decode(read(dest / "manifest.json", JSON_MAX))
            assignments = []
            for row in generated["parts"]:
                maps = {
                    k: row[k]
                    for k in ("texture", "normalMap", "roughnessMap", "metalnessMap")
                    if row.get(k)
                }
                for filename in maps.values():
                    key = "Generated/" + portable(filename)
                    if key not in result:
                        result[key] = ("generated-map", read(relative(dest, filename)))
                assignments.append({"source": row["source"], "part": row["node"], "maps": maps})
            metadata = {
                "schema": "joltcad.generated-maps.v1",
                "generator": generated["generator"],
                "sourceSha256": digest(source_data),
                "assignments": assignments,
            }
            result["Generated/Materials.json"] = ("metadata", encode(metadata, pretty=True))
    return result


def pack(source, out, *, base=None, thumbnail=False, bake_maps=False, binary=None, **kwargs):
    source, out = Path(source), Path(out).absolute()
    unused(out)
    obj, origins, missing = inventory(source, **kwargs)
    require(not missing, "missing project assets: " + ", ".join(missing))
    if thumbnail or bake_maps:
        original = obj["files"]
        files = generate(source, out, origins, obj, binary, thumbnail, bake_maps)
        obj, origins, missing = inventory(source, generated=files, **kwargs)
        require(not missing, "missing project assets: " + ", ".join(missing))
        require(
            all(obj["files"][n]["sha256"] == row["sha256"] for n, row in original.items()),
            "input changed while generating derivatives",
        )
    validate_manifest(obj)
    reuse, base_id = set(), None
    if base:
        with open_archive(base) as (archive, previous):
            require(not previous.get("base"), "use a full archive as the incremental base")
            base_id = previous["revision"]
            for key in sorted(origins):
                if "objects/" + key in archive.NameToInfo:
                    blob(archive, key)
                    reuse.add(key)
    envelope = {"base": base_id, "project": obj, "revision": digest(encode(obj))}
    metadata = encode(envelope)
    require(len(metadata) <= JSON_MAX, "manifest exceeds 16 MiB")
    with tempfile.TemporaryDirectory(dir=out.parent) as tmp:
        tmpfile = Path(tmp) / "Archive.zip"
        with zipfile.ZipFile(tmpfile, "x", allowZip64=False) as z:
            put(z, "Manifest.json", metadata)
            for key in sorted(set(origins) - reuse):
                put(z, "objects/" + key, bytes_at(origins, key))
        with open_archive(tmpfile) as (z, env):
            require(env == envelope, "archive reread mismatch")
        publish(tmpfile, out)
    return {
        "revision": envelope["revision"],
        "base": base_id,
        "files": len(obj["files"]),
        "stored": len(origins) - len(reuse),
        "reused": len(reuse),
        "archiveBytes": out.stat().st_size,
    }


def unpack(source, out, *, base=None, rebuild=False, binary=None):
    with ExitStack() as stack:
        z, envelope = stack.enter_context(open_archive(source))
        full = None
        if envelope.get("base"):
            require(base, f"incremental archive requires --base at revision {envelope['base']}")
            full, old = stack.enter_context(open_archive(base))
            require(
                not old.get("base") and old["revision"] == envelope["base"],
                "incorrect full archive base",
            )
        else:
            require(not base, "a full archive does not take --base")
        obj = envelope["project"]
        result = {"revision": envelope["revision"], "entry": obj["entry"], "files": len(obj["files"])}
        with directory(out) as stage:
            root = stage / "Project"
            root.mkdir()
            write_json(stage / "Manifest.json", envelope)
            for name, item in sorted(obj["files"].items()):
                key = item["sha256"]
                archive = z if "objects/" + key in z.NameToInfo else full
                require(
                    archive and "objects/" + key in archive.NameToInfo, f"missing {name} version {key}"
                )
                require(
                    archive.getinfo("objects/" + key).file_size == item["bytes"],
                    f"{name} length mismatch",
                )
                data = blob(archive, key)
                require(
                    sorted(dependencies(name, data)) == item["dependencies"],
                    f"{name} dependency list differs from manifest",
                )
                path = relative(root, name)
                path.parent.mkdir(parents=True, exist_ok=True)
                write(path, data)
            entry = relative(root, obj["entry"])
            if rebuild:
                require(entry.suffix in (".jolt", ".forge"), "--rebuild needs a native source recipe")
                from .common import recipe
                from .gltf import Model

                exe = engine(binary)
                rebuild_dir = stage / "Rebuilt"
                rebuild_dir.mkdir()
                scene, check = build(rebuild_dir, exe, *recipe(entry))
                run([exe, "export", scene, rebuild_dir / "Scene.glb"], rebuild_dir)
                model = Model.load(rebuild_dir / "Scene.glb")
                result["rebuilt"] = {
                    "check": check,
                    "sha256": digest(model.original),
                    "metersZUp": model.extent(),
                    "triangles": model.triangles,
                }
        return result
