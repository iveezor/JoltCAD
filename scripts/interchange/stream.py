"""Versioned, independently loadable assemblies. Native journals remain individually bounded."""

from __future__ import annotations

from collections import OrderedDict
import copy
import gc
from pathlib import Path
import re
import tempfile
import time
import tracemalloc

from .common import (
    FILE_MAX,
    HEX,
    ID,
    JSON_MAX,
    MIB,
    RECIPE_MAX,
    TOTAL_MAX,
    assets,
    build,
    commands,
    decode,
    digest,
    directory,
    encode,
    engine,
    integer,
    portable,
    publish,
    read,
    recipe,
    relative,
    require,
    run,
    unused,
    vector,
    write,
    write_json,
)
from .geometry import add, yup
from .gltf import Model, glb

SCHEMA = "joltcad.stream.v1"
KINDS = {"mesh": ".bin", "recipe": ".bin", "texture": ".png", "snapshot": ".glb"}
SECTION_MAX = 1024
STORE_MAX = 8 * TOTAL_MAX


def label(name):
    require(
        isinstance(name, str) and ID.fullmatch(name) and name not in (".", "..", "-"),
        "expected a 1..64 character section or project ID",
    )
    return name


def blob_path(ref):
    require(HEX.fullmatch(ref["sha256"]) and ref["kind"] in KINDS, "invalid stream asset reference")
    integer(ref["bytes"], 1, FILE_MAX)
    return "objects/" + ref["sha256"] + KINDS[ref["kind"]]


def store(root, kind, data):
    ref = {"sha256": digest(data), "kind": kind, "bytes": len(data)}
    path = relative(root, blob_path(ref))
    if path.exists():
        require(read(path) == data, f"stream version collision at {path.name}")
    else:
        write(path, data)
    return ref


def version(item):
    return digest(encode({key: value for key, value in item.items() if key != "revision"}))


def references(item, editable=True):
    yield item["snapshot"]
    if editable and "recipe" in item:
        yield item["recipe"]
        yield from item["meshes"]
        yield from item["assets"].values()


def dependencies(index):
    validate(index)
    result = {}
    for section in index["sections"]:
        for ref in references(section):
            result[blob_path(ref)] = {"recipe": "stream", "snapshot": "snapshot"}.get(
                ref["kind"], ref["kind"]
            )
    return result


def validate(index):
    require(
        index["schema"] == SCHEMA and index["revision"] == version(index),
        "bad stream revision or schema",
    )
    require(1 <= len(index["sections"]) <= SECTION_MAX, "expected 1..1024 sections")
    sections = {}
    total_bytes = 0
    for item in index["sections"]:
        key = label(item["id"])
        require(
            key not in sections and item["revision"] == version(item), f"{key}: invalid section version"
        )
        label(item["project"])
        require(item["snapshot"]["kind"] == "snapshot", "missing mesh snapshot")
        if "recipe" in item:
            require(
                item["recipe"]["kind"] == "recipe" and all(r["kind"] == "mesh" for r in item["meshes"]),
                "invalid recipe reference",
            )
            integer(item["journalBytes"], 1, RECIPE_MAX)
            require(HEX.fullmatch(item["sourceSha256"]), "invalid section source hash")
            require(
                all(
                    r["kind"] == "texture" and "/" not in portable(k) and k.endswith(".png")
                    for k, r in item["assets"].items()
                ),
                "invalid texture link",
            )
        integer(item["triangles"], 1, 1_000_000)
        vector(item["offset"], 3, 1e6)
        lo, hi = item["bounds"]
        require(all(x <= y for x, y in zip(vector(lo), vector(hi))), "invalid visible bounds")
        require(
            isinstance(item["requires"], list) and len(item["requires"]) <= SECTION_MAX,
            "invalid section dependencies",
        )
        require(len(set(item["requires"])) == len(item["requires"]), "duplicate section dependency")
        for ref in references(item):
            blob_path(ref)
            total_bytes += ref["bytes"]
        require(total_bytes <= STORE_MAX, "assembly reference budget exceeds 8 GiB")
        sections[key] = item

    visited = set()

    def visit(k, stack):
        require(k in sections, f"missing section dependency {k!r}")
        require(k not in stack and len(stack) < 128, "cycle or excessive assembly depth")
        if k not in visited:
            for dep in sections[k]["requires"]:
                visit(dep, stack | {k})
            visited.add(k)

    for key in sections:
        visit(key, set())
    require(
        index["totalJournalBytes"] == sum(s.get("journalBytes", 0) for s in sections.values()),
        "assembly journal byte count mismatch",
    )
    return sections


def compact(source, root):
    """Externalize geometry, keeping comments, IDs, transforms and formatting editable."""
    entries, meshes = [], []
    prefix = re.compile(
        rb"\s*(?:mesh\s+\S+|polycage\s+\S+\s+\S+|reshape\s+\S+\s+(?:mesh|polycage\s+\S+))\s+"
    )
    cursor = 0
    for line in re.finditer(rb"[^\n]+", source):
        for command in re.finditer(rb"[^;]+", line[0].split(b"//", 1)[0]):
            match = prefix.match(command[0])
            if not match:
                continue
            start = line.start() + command.start() + match.end()
            payload = re.split(rb"\s+[@^:]", command[0][match.end() :], maxsplit=1)[0].rstrip()
            require(payload and b"/" in payload, "missing mesh vertex/index payload")
            entries.extend([source[cursor:start].decode(), {"mesh": len(meshes)}])
            cursor = start + len(payload)
            meshes.append(store(root, "mesh", payload))
    entries.append(source[cursor:].decode())
    text = encode({"schema": "joltcad.recipe.v1", "fragments": entries})
    require(len(text) <= JSON_MAX, "compact recipe metadata too large")
    return store(root, "recipe", text), meshes


def expand(section, getter):
    require("recipe" in section, f"{section['id']}: snapshot-only section has no editable recipe")
    spec = decode(getter(section["recipe"]))
    require(spec["schema"] == "joltcad.recipe.v1", "unknown section recipe format")
    body = bytearray()
    count = 0
    for item in spec["fragments"]:
        if isinstance(item, str):
            command = item.encode()
        else:
            i = integer(item["mesh"], 0, len(section["meshes"]) - 1)
            require(i == count, "invalid mesh fragment order")
            count += 1
            command = getter(section["meshes"][i])
            require(not re.search(rb"[;\n\r]|//", command), "unexpected mesh fragment delimiter")
        body.extend(command)
        require(len(body) <= RECIPE_MAX, "expanded recipe exceeds 4 MiB")
    require(
        count == len(section["meshes"])
        and digest(body) == section["sourceSha256"]
        and len(body) == section["journalBytes"],
        "expanded journal differs from indexed source",
    )
    require(
        assets(bytes(body)).keys() == section["assets"].keys(),
        "texture references disagree with journal",
    )
    return bytes(body), {k: getter(ref) for k, ref in section["assets"].items()}


def section(root, spec, binary, *, source=None, textures=None, model=None):
    entry = {
        "id": label(spec["id"]),
        "project": label(spec.get("project", "main")),
        "offset": list(vector(spec.get("offset", [0, 0, 0]), 3, 1e6)),
        "requires": spec.get("requires", []),
    }
    if source is not None:
        compact_recipe, meshes = compact(source, root)
        entry.update(
            recipe=compact_recipe,
            meshes=meshes,
            journalBytes=len(source),
            sourceSha256=digest(source),
            assets={k: store(root, "texture", v) for k, v in textures.items()},
        )
        with tempfile.TemporaryDirectory(dir=root) as tmp:
            stage = Path(tmp)
            scene, _ = build(stage, binary, source, textures)
            run([binary, "export", scene, stage / "Scene.glb"], stage)
            model = Model.load(stage / "Scene.glb")
    require(model, "missing model or recipe")
    entry["snapshot"] = store(root, "snapshot", model.snapshot())
    entry["bounds"] = [list(add(p, entry["offset"])) for p in model.extent()]
    entry["triangles"] = model.triangles
    entry["revision"] = version(entry)
    return entry


def finalize(sections):
    index = {
        "schema": SCHEMA,
        "sections": sections,
        "totalJournalBytes": sum(s.get("journalBytes", 0) for s in sections),
    }
    index["revision"] = version(index)
    validate(index)
    require(len(encode(index, pretty=True)) <= JSON_MAX - 1, "assembly index exceeds 16 MiB")
    return index


def create(source, out, binary=None):
    source = Path(source)
    spec = decode(read(source, JSON_MAX))
    require(
        spec["schema"] == "joltcad.assembly.v1" and set(spec) == {"schema", "sections"},
        "expected joltcad.assembly.v1 with sections",
    )
    require(1 <= len(spec["sections"]) <= SECTION_MAX, "expected 1..1024 sections")
    sections = []
    size = 0
    with directory(out) as stage:
        (stage / "objects").mkdir()
        for item in spec["sections"]:
            require(
                set(item) <= {"id", "project", "source", "offset", "requires"}, "unknown assembly field"
            )
            path = relative(source.parent, item["source"])
            try:
                if path.suffix in (".forge", ".jolt"):
                    data, textures = recipe(path)
                    part = section(stage, item, engine(binary), source=data, textures=textures)
                else:
                    part = section(stage, item, None, model=Model.load(path))
            except (OSError, ValueError) as exc:
                raise ValueError(f"section {item['id']}: {exc}") from exc
            size += sum(r["bytes"] for r in references(part))
            require(size <= STORE_MAX, "assembly exceeds 8 GiB")
            sections.append(part)
        index = finalize(sections)
        write_json(stage / "Index.json", index)
    return {
        "revision": index["revision"],
        "totalJournalBytes": index["totalJournalBytes"],
        "sections": {s["id"]: s["revision"] for s in sections},
        "assets": len(dependencies(index)),
    }


class Cache:
    def __init__(self, root, limit):
        self.root = root
        self.entries = OrderedDict()
        self.held = self.read_count = self.bytes_read = self.hits = 0
        self.limit = integer(limit, 0, 512) * MIB

    def get(self, ref):
        name = blob_path(ref)
        if name in self.entries:
            self.hits += 1
            self.entries.move_to_end(name)
            require(len(self.entries[name]) == ref["bytes"], f"inconsistent reference size: {name}")
            return self.entries[name]
        try:
            raw = read(relative(self.root, name), ref["bytes"])
        except FileNotFoundError as exc:
            raise ValueError(f"missing {ref['kind']} asset {name}") from exc
        require(len(raw) == ref["bytes"] and digest(raw) == ref["sha256"], f"corrupt asset {name}")
        self.read_count += 1
        self.bytes_read += len(raw)
        if len(raw) <= self.limit:
            while self.held + len(raw) > self.limit:
                self.held -= len(self.entries.popitem(last=False)[1])
            self.held += len(raw)
            self.entries[name] = raw
        return raw

    def measure(self, wanted):
        reads, count, hits = self.bytes_read, self.read_count, self.hits
        gc.collect()
        tracemalloc.reset_peak()
        before = tracemalloc.get_traced_memory()[0]
        start = time.perf_counter()
        for item, ref in wanted:
            try:
                self.get(ref)
            except ValueError as exc:
                raise ValueError(f"section {item['id']}: {exc}") from exc
        elapsed = time.perf_counter() - start
        current, peak = tracemalloc.get_traced_memory()
        return {
            "seconds": elapsed,
            "beforeBytes": before,
            "retainedBytes": current,
            "peakBytes": peak,
            "extraPeakBytes": peak - before,
            "cacheBytes": self.held,
            "readBytes": self.bytes_read - reads,
            "reads": self.read_count - count,
            "hits": self.hits - hits,
        }


def select(sections, project, names, visible):
    if project:
        require(project in {i["project"] for i in sections.values()}, f"unknown project {project}")
    if names:
        require(all(k in sections for k in names), "unknown section in selection")
    if visible:
        box = vector(visible, 6)
        require(all(a <= b for a, b in zip(box, box[3:])), "invalid visible bounds")
    chosen, pending = set(), []
    for key, item in sections.items():
        if (project and item["project"] != project) or (names and key not in names):
            continue
        lo, hi = item["bounds"]
        if visible and any(a > b or c < d for a, b, c, d in zip(lo, box[3:], hi, box)):
            continue
        pending.append(key)
    while pending:
        key = pending.pop()
        if key not in chosen:
            chosen.add(key)
            pending.extend(sections[key]["requires"])
    require(chosen, "no sections intersect the selection")
    return [v for k, v in sections.items() if k in chosen]


def placed(model, section):
    """Move unskinned roots and skeletons, leaving skinned meshes as glTF scene roots."""
    if not any(section["offset"]):
        return model.snapshot()
    doc = copy.deepcopy(model.doc)
    scene = doc["scenes"][doc.get("scene", 0)]
    nodes = doc["nodes"]
    roots = scene["nodes"]
    static = [i for i in roots if "skin" not in nodes[i]]
    require(static, "cannot place a section with no transformable root")
    scene["nodes"] = [i for i in roots if "skin" in nodes[i]] + [len(nodes)]
    nodes.append(
        {"name": "Section." + section["id"], "translation": yup(section["offset"]), "children": static}
    )
    return glb(doc, model.binary)


def load(
    index_path, out, *, project=None, names=(), visible=None, editable=False, cache_mib=64, combine=False
):
    index_path = Path(index_path)
    index = decode(read(index_path, JSON_MAX))
    sections = select(validate(index), project, names, visible)
    cache = Cache(index_path.parent, cache_mib)
    wanted = [(s, r) for s in sections for r in references(s, editable)]
    require(sum(r["bytes"] for _, r in wanted) <= TOTAL_MAX, "select fewer than 1 GiB of data")
    traced = tracemalloc.is_tracing()
    if not traced:
        tracemalloc.start()
    try:
        cold, warm = cache.measure(wanted), cache.measure(wanted)
    finally:
        if not traced:
            tracemalloc.stop()
    report = {
        "revision": index["revision"],
        "totalJournalBytes": index["totalJournalBytes"],
        "cold": cold,
        "warm": warm,
        "sections": [],
    }
    with directory(out) as stage:
        for i, item in enumerate(sections):
            folder = stage / f"Section{i + 1:04d}"
            folder.mkdir()
            data = cache.get(item["snapshot"])
            model = Model.from_glb(data)
            expected = [list(add(p, item["offset"])) for p in model.extent()]
            require(expected == item["bounds"], f"{item['id']}: indexed bounds disagree with snapshot")
            require(model.triangles == item["triangles"], f"{item['id']}: triangle count mismatch")
            write(folder / "Scene.glb", placed(model, item))
            if editable and "recipe" in item:
                journal, images = expand(item, cache.get)
                write(folder / "Scene.jolt", journal)
                for name, image in images.items():
                    write(relative(folder, name), image)
            report["sections"].append(
                {
                    "id": item["id"],
                    "folder": folder.name,
                    "revision": item["revision"],
                    "bounds": item["bounds"],
                    "offset": item["offset"],
                    "editable": "recipe" in item,
                    "triangles": model.triangles,
                }
            )
        if combine:
            from .merge_glb import combine as combine_glbs

            combine_glbs(stage, report["sections"])
        write_json(stage / "Loaded.json", report)
    return report


def splice_before_require(source, patch):
    last_op = last_start = None
    for line in re.finditer(rb"[^\n]+", source):
        for command in re.finditer(rb"[^;]+", line[0].split(b"//", 1)[0]):
            match = re.search(rb"\S+", command[0])
            if match:
                last_op = match[0]
                last_start = line.start() + command.start() + match.start()
    body = patch.rstrip(b"\r\n") + b"\n"
    if last_op == b"require":
        line_start = source.rfind(b"\n", 0, last_start) + 1
        insert_at = line_start if not source[line_start:last_start].strip() else last_start
        prefix, suffix = source[:insert_at], source[insert_at:]
        sep = b"\n" if prefix and not prefix.endswith(b"\n") else b""
        return prefix + sep + body + suffix
    sep = b"\n" if source and not source.endswith(b"\n") else b""
    return source + sep + body


def edit(index_path, key, patch, out, revision, binary=None):
    """Publish immutable blobs first and a fresh sibling index last. No historical index is mutated."""
    index_path, patch, out = Path(index_path).absolute(), Path(patch), Path(out).absolute()
    require(
        out.parent.resolve() == index_path.parent.resolve() and out.suffix == ".json",
        "new index must be a sibling .json in the same store",
    )
    unused(out)
    require(patch.suffix == ".jolt", "expected a .jolt patch")
    index = decode(read(index_path, JSON_MAX))
    sections = validate(index)
    require(key in sections, f"unknown section {key}")
    previous = sections[key]
    require(revision == previous["revision"], "stale section revision")
    cache = Cache(index_path.parent, 64)
    source, deps = expand(previous, cache.get)
    changes = read(patch, RECIPE_MAX)
    require(any(commands(changes)), "empty edit")
    updated = splice_before_require(source, changes)
    require(len(updated) <= RECIPE_MAX, "edited section exceeds 4 MiB, split the section")
    for name in assets(changes):
        if name not in deps:
            deps[name] = read(relative(patch.parent, name), 64 * MIB)
    with tempfile.TemporaryDirectory(dir=out.parent) as tmp:
        stage = Path(tmp)
        (stage / "objects").mkdir()
        part = section(stage, previous, engine(binary), source=updated, textures=deps)
        require(part["revision"] != previous["revision"], "edit did not change the section")
        sections[key] = part
        new = finalize(list(sections.values()))
        write_json(stage / "Index.json", new)
        for file in (stage / "objects").iterdir():
            dest = relative(out.parent, "objects/" + file.name)
            if dest.exists():
                require(read(file) == read(dest), "existing blob has wrong content")
            else:
                publish(file, dest)
        publish(stage / "Index.json", out)
    return {
        "revision": new["revision"],
        "section": key,
        "oldVersion": revision,
        "newVersion": part["revision"],
        "readBytes": cache.bytes_read,
        "bounds": part["bounds"],
    }
