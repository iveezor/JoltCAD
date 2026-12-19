"""Validate and compile a closed, versioned graph to deterministic native commands."""

from __future__ import annotations

import copy
import re
from dataclasses import dataclass

from .recipes import Builder, KINDS, SHAPES, Product, fmt, words
from .values import (
    COMMAND_LIMIT,
    FORMAT,
    SOURCE_LIMIT,
    TYPES,
    Error,
    Values,
    check_keys,
    count,
    digest,
    encoded,
    evaluate,
    identifier,
    items,
    native_id,
    parameters,
    require,
    string,
    syntax,
)

RECIPE_ID = re.compile(r"[A-Za-z][A-Za-z0-9_]{0,31}@[1-9]\d{0,5}")
FEATURE_KEYS = "kind label tags role args mods after suppressed mat mirror attach overrides joint light"
EDIT_KEYS = "label tags args mods suppressed mat overrides light"
LOCK_KEYS = "objects seams materials joints features params"
LIMIT_KEYS = "triangles required dimensions keep_out locks quality references masks notes"
SCHEMA = {
    "format": FORMAT,
    "graph": "params + features keyed by permanent IDs, views and limits",
    "types": list(TYPES),
    "feature_keys": FEATURE_KEYS.split(),
    "kinds": list(KINDS),
    "edit": {"set": {"parameter": "typed value or =expression"}, "features": {"id": EDIT_KEYS.split()}},
    "limits": LIMIT_KEYS.split(),
    "locks": LOCK_KEYS.split(),
    "caps": {
        "features": 512,
        "params": 256,
        "views": 4,
        "proposals": 8,
        "repairs": 2,
        "source_bytes": SOURCE_LIMIT,
        "command_bytes": COMMAND_LIMIT,
    },
}


def migrate(doc):
    """Import the flat v1 interchange file. Never rewrite the input or native journal."""
    require(isinstance(doc, dict), "expected a recipe object")
    if doc.get("format") == "jolt.design/1":
        doc = copy.deepcopy(doc)
        check_keys(doc, "format units seed parameters parts cameras budget notes", "parts cameras", "v1")
        params, features = {}, {}
        for p in items(doc.pop("parameters", [])):
            check_keys(p, "id type value min max label", "id type value")
            key = identifier(p.pop("id"))
            require(key not in params, f"duplicate v1 parameter {key}")
            params[key] = p
        for f in items(doc.pop("parts"), 1, 512):
            require(isinstance(f, dict) and "id" in f, "v1 part needs id")
            key = identifier(f.pop("id"))
            require(key not in features, f"duplicate v1 part {key}")
            if "name" in f:
                f["label"] = f.pop("name")
            features[key] = f
        doc.update(
            format=FORMAT,
            params=params,
            features=features,
            views=doc.pop("cameras"),
            limits={"triangles": doc.pop("budget", 250000), "notes": doc.pop("notes", [])},
        )
    require(doc.get("format") == FORMAT, f"expected {FORMAT} or jolt.design/1", "format")
    return doc


def library(recipes, seal=False):
    require(isinstance(recipes, dict) and len(recipes) <= 64, "expected up to 64 library entries")
    visited = {}

    def visit(name, depth=0):
        if name in visited:
            return visited[name]
        require(depth < 8, "recipe dependency cycle or depth exceeds 8", "cycle")
        require(name in recipes and RECIPE_ID.fullmatch(name), "expected pinned recipe ID@version", "library")
        entry = recipes[name]
        check_keys(entry, "base inputs args sha256", "base inputs args", name)
        base = string(entry["base"])
        parent = None if base in SHAPES else visit(base, depth + 1)
        require(
            isinstance(entry["inputs"], dict)
            and len(entry["inputs"]) <= 32
            and isinstance(entry["args"], dict),
            "invalid recipe inputs or arguments",
            "library",
        )
        for arg, kind in entry["inputs"].items():
            identifier(arg)
            require(
                arg not in ("mm", "cm", "m", "inch", "ft", "deg", "rad", "s", "ms", "pi")
                and kind in (*TYPES, "field", "path"),
                f"invalid library input {arg}",
                "library",
            )
        key = digest([name, base, parent, entry["inputs"], entry["args"]])
        if seal:
            entry["sha256"] = key
        require(
            entry.get("sha256") == key,
            f"recipe approval digest mismatch for {name}",
            "library",
            suggestion="review, version and seal the library before importing",
        )
        visited[name] = key
        return key

    for recipe in recipes:
        visit(recipe)
    return visited


def expand(recipes, kind, args, values):
    """Bind typed parameters in local scopes. No file lookup, callbacks or recursion by data."""
    budget = [50000]

    def subst(value, lookup):
        budget[0] -= 1
        require(budget[0] >= 0, "recipe expansion limit", "limit")
        if isinstance(value, str) and value.startswith("="):
            return evaluate(syntax(value[1:].strip()), lookup)
        if isinstance(value, list):
            return [subst(x, lookup) for x in value]
        if isinstance(value, dict):
            return {k: subst(x, lookup) for k, x in value.items()}
        return value

    for _ in range(8):
        if kind in KINDS:
            return kind, args
        require(kind in recipes, f"unknown kind or unpinned recipe {kind}", "library")
        recipe = recipes[kind]
        require(
            args.keys() == recipe["inputs"].keys(),
            f"inputs differ from {kind}",
            "library",
            expected=sorted(recipe["inputs"]),
        )
        scope = {k: values.read(subst(args[k], values.lookup), t) for k, t in recipe["inputs"].items()}

        def lookup(key):
            require(key in scope, f"unbound library input {key}", "library")
            return scope[key]

        args = subst(recipe["args"], lookup)
        kind = recipe["base"]
    raise Error("limit", "recipe expansion depth exceeded")


def references(key, f, recipes):
    kind = string(f["kind"])
    deps = {}
    for d in items(f.get("after", []), 0, 64):
        deps[identifier(d)] = "order"
    if "attach" in f:
        deps[identifier(f["attach"])] = "profile"
    if "joint" in f:
        deps[identifier(f["joint"])] = "joint"

    def find(obj):
        if isinstance(obj, dict):
            if "mat" in obj and obj["mat"] != "default":
                deps[identifier(obj["mat"])] = "material"
            if "palette" in obj:
                for m in items(obj["palette"], 1, 12):
                    if m != "default":
                        deps[identifier(m)] = "material"
            for v in obj.values():
                find(v)

    find(f)
    while kind in recipes:
        find(recipes[kind]["args"])
        kind = recipes[kind]["base"]
    require(kind in KINDS, f"unknown kind {kind}", "kind")
    args = f.get("args", {})
    require(isinstance(args, dict), f"expected arguments for {key}")
    if kind == "joint" and "parent" in args:
        deps[identifier(args["parent"])] = "joint"
    if kind == "clip":
        require(isinstance(args.get("tracks"), dict), "expected clip tracks")
        for joint in args["tracks"]:
            deps[identifier(joint)] = "joint"
    if kind not in SHAPES:
        require(
            not ({"mat", "joint", "mods", "mirror", "attach", "overrides", "light"} & f.keys()),
            f"{kind} cannot take geometry modifiers",
        )
    require("attach" not in f or kind in ("curve", "ornament"), "only curves and ornaments attach")
    if kind == "cut":
        require("mat" not in f, "use the cut palette to specify materials")
    return kind, deps


def no_params(name):
    raise Error("reference", f"{name} is not allowed in frozen views or limits")


def cameras(doc, values):
    views = doc["views"]
    require(isinstance(views, dict) and 1 <= len(views) <= 4, "expected 1..4 fixed views")
    result = {}
    for name, c in sorted(views.items()):
        identifier(name)
        check_keys(c, "eye target lens sensor size ev", "eye target lens size", f"view {name}")
        eye, target = values.vector(c["eye"]), values.vector(c["target"])
        w, h = [count(n, 16, 2048, "view resolution") for n in items(c["size"], 2, 2)]
        lens, sensor, ev = (
            values.number(c[k] if k in c else default)
            for k, default in (("lens", 50), ("sensor", 36), ("ev", 0))
        )
        require(
            1 <= lens <= 1000 and 1 <= sensor <= 200 and -12 <= ev <= 12 and w * h <= 2097152,
            "camera outside fixed review limits",
        )
        result[name] = f"camera {name} {words((*eye, *target, lens, sensor))} {w} {h} {fmt(ev)}"
    return result


def validate_limits(doc, values):
    limits = doc["limits"]
    check_keys(limits, LIMIT_KEYS, "triangles", "design limits")
    count(limits["triangles"], 4, 400000, "triangle budget")
    for note in items(limits.get("notes", []), 0, 32):
        string(note, 1024)
    locks = limits.get("locks", {})
    check_keys(locks, LOCK_KEYS, where="locks")
    for channel, names in locks.items():
        for name in items(names, 0, 512):
            if channel == "params":
                require(name in doc.get("params", {}), f"unknown locked parameter {name}")
            elif channel in ("features", "materials", "joints"):
                target = doc["features"].get(identifier(name))
                require(
                    target and (channel == "features" or target["kind"] == channel[:-1]),
                    f"invalid {channel} lock {name}",
                )
            else:
                native_id(name)
    for name in items(limits.get("required", []), 0, 512):
        native_id(name)
    for dim in items(limits.get("dimensions", []), 0, 128):
        check_keys(dim, "target axis value tolerance", "target axis value tolerance", "dimension")
        native_id(dim["target"])
        require(
            dim["axis"] in ("x", "y", "z")
            and values.length(dim["value"]) > 0
            and values.length(dim["tolerance"]) >= 0,
            "invalid dimensional limit",
        )
    for zone in items(limits.get("keep_out", []), 0, 64):
        check_keys(zone, "id min max exclude", "id min max", "keep-out")
        identifier(zone["id"])
        require(
            all(a < b for a, b in zip(values.vector(zone["min"]), values.vector(zone["max"]))),
            "invalid keep-out bounds",
        )
        for name in items(zone.get("exclude", []), 0, 256):
            native_id(name)
    refs = limits.get("references", {})
    require(isinstance(refs, dict) and len(refs) <= 16, "invalid references")
    for key, ref in refs.items():
        identifier(key)
        check_keys(ref, "view sha256 note", "view sha256", "reference")
        require(
            ref["view"] in doc["views"]
            and isinstance(ref["sha256"], str)
            and re.fullmatch("[0-9a-f]{64}", ref["sha256"]),
            "invalid reference",
        )
        if "note" in ref:
            string(ref["note"], 512)
    for mask in items(limits.get("masks", []), 0, 8):
        check_keys(mask, "image threshold pixels mode", "image", "protected mask")
        require(
            mask["image"] in refs and mask.get("mode", "appearance") in ("appearance", "direct"),
            "unknown reference mask or mode",
        )
        count(mask.get("threshold", 8), 0, 255)
        count(mask.get("pixels", 0), 0, 2097152)
    for q in items(limits.get("quality", []), 0, 16):
        check_keys(q, "view target min_pixels max_changed max_rgb reference min_tris", "view", "quality")
        require(
            q["view"] in doc["views"]
            and any(k in q for k in ("min_pixels", "max_changed", "max_rgb", "min_tris")),
            "invalid view quality limit",
        )
        for k in ("min_pixels", "min_tris"):
            if k in q:
                count(q[k], 1, 2097152)
                native_id(q.get("target"))
        if "max_changed" in q:
            count(q["max_changed"], 0, 2097152)
        if "max_rgb" in q:
            require(
                type(q["max_rgb"]) in (int, float) and 0 <= q["max_rgb"] <= 255,
                "expected a mean RGB limit in [0,255]",
            )
        if "reference" in q:
            require(
                q["reference"] in refs and refs[q["reference"]]["view"] == q["view"],
                "quality reference has the wrong view",
            )


@dataclass
class Graph:
    doc: dict
    params: dict
    formula_inputs: dict
    features: dict
    kinds: dict
    dependencies: dict
    reads: dict
    keys: dict
    products: dict
    owners: dict
    cameras: dict
    source: bytes
    rebuilt: list
    values: Values

    def names(self, target):
        if target in self.products:
            names = sorted(self.products[target].materials)
        else:
            names = [target] if target in self.owners else []
        require(names, f"no active result for {target}", "selection", feature=target)
        return names

    def command_owner(self, index):
        for key, p in self.products.items():
            index -= len(p.lines)
            if index <= 0:
                return key
        return None

    def users(self, parameter):
        reach = {parameter}
        for key, deps in self.formula_inputs.items():
            if deps & reach:
                reach.add(key)
        # Definitions need not be in topological order.
        for _ in range(len(self.formula_inputs)):
            more = {p for p, deps in self.formula_inputs.items() if deps & reach} - reach
            if not more:
                break
            reach.update(more)
        users = set()
        for key in self.products:
            if self.reads[key] & reach or users.intersection(self.dependencies[key]):
                users.add(key)
        return users


def compile_graph(doc, old=None, staging=None):
    check_keys(
        doc,
        "format units seed params features views limits recipes lighting",
        "format features views limits",
        "recipe",
    )
    require(doc["format"] == FORMAT, f"expected {FORMAT}")
    require(len(encoded(doc)) <= SOURCE_LIMIT, "recipe size limit", "limit")
    features = doc["features"]
    require(isinstance(features, dict) and 1 <= len(features) <= 512, "expected 1..512 features")
    seed = count(doc.get("seed", 0), 0, 2147483647, "seed")
    recipes = doc.get("recipes", {})
    pins = library(recipes)
    params, formula_inputs = parameters(doc)
    unit = doc.get("units", "m")
    frozen = Values(unit, no_params)
    views = cameras(doc, frozen)
    products, owners, keys, reads, dependencies, kinds = {}, {}, {}, {}, {}, {}
    active, rebuilt, commands = [], [], []
    size = 0
    for k, f in features.items():
        try:
            require(identifier(k) not in ("default", "DFMaskBlack", "DFMaskWhite"), "reserved feature ID")
            require(k not in params, "feature and parameter IDs must be distinct")
            check_keys(f, FEATURE_KEYS, "kind", k)
            for key in ("label", "role"):
                if key in f:
                    string(f[key])
            for tag in items(f.get("tags", []), 0, 32):
                string(tag, 64)
            require(
                type(f.get("suppressed", False)) is bool and isinstance(f.get("overrides", {}), dict),
                "invalid suppression or result overrides",
            )
            kinds[k], dependencies[k] = references(k, f, recipes)
        except Error as exc:
            raise exc.for_feature(k)
    validate_limits(doc, frozen)

    def build(k):
        nonlocal size
        if k in products:
            return
        require(
            k not in active and len(active) < 64, "feature cycle or depth limit", "cycle", path=active + [k]
        )
        active.append(k)
        spec = features[k]
        for dep, role in sorted(dependencies[k].items()):
            require(
                dep in features and (role == "order" or role == kinds[dep]),
                f"missing or wrong {role} dependency {dep}",
                "reference",
                feature=k,
            )
            build(dep)
            require(
                spec.get("suppressed") or not features[dep].get("suppressed") or role == "order",
                f"{k} needs suppressed feature {dep}",
                "suppressed",
                feature=k,
                dependency=dep,
            )
        active.pop()
        reads[k] = set()

        def lookup(name):
            require(name in params, f"unknown parameter {name}", "reference")
            reads[k].add(name)
            return params[name]

        try:
            core = {a: b for a, b in spec.items() if a not in ("label", "role", "tags", "after")}
            keys[k] = digest(
                [
                    core,
                    seed,
                    unit,
                    pins.get(spec["kind"]),
                    products[spec["attach"]].surface if "attach" in spec else None,
                ]
            )
            saved = staging.get(k) if staging is not None else None
            if saved and saved[0] == keys[k] and all(params.get(p) == q for p, q in saved[1].items()):
                reads[k], product = set(saved[1]), saved[2]
            elif (
                old
                and old.keys.get(k) == keys[k]
                and all(old.params[p] == params.get(p) for p in old.reads[k])
            ):
                reads[k] = old.reads[k]
                product = old.products[k]
            else:
                values = Values(unit, lookup)
                kind, args = expand(recipes, spec["kind"], spec.get("args", {}), values)
                product = Builder(k, spec, values, seed, products).build(kind, args)
                if spec.get("suppressed"):
                    product = Product(source_hash=digest([]))
                rebuilt.append(k)
            if staging is not None:
                staging[k] = (keys[k], {p: params[p] for p in reads[k]}, product)
            products[k] = product
            size += product.nbytes
            require(
                size <= COMMAND_LIMIT and len(commands) + len(product.lines) <= 32768,
                "native output limit",
                "limit",
            )
            commands.extend(product.lines)
            for name, mat in product.materials.items():
                require(
                    name not in owners
                    and (
                        mat == "default"
                        or (mat in products and kinds[mat] == "material" and products[mat].lines)
                    ),
                    f"duplicate output or missing material for {name}",
                    "reference",
                )
                owners[name] = k
            require(len(owners) <= 4096, "too many emitted objects", "limit")
        except Error as exc:
            raise exc.for_feature(k)
        except (TypeError, KeyError, IndexError, AttributeError, ArithmeticError) as exc:
            raise Error("schema", f"invalid arguments for {k}", feature=k) from exc

    for k in sorted(features):
        build(k)
    require(owners, "recipe has no active geometry")
    commands.extend(views.values())
    light = doc.get("lighting", "studio")
    require(light in ("classic", "solid", "studio"), "unknown lighting mode")
    commands.extend(["lighting " + light, "require " + str(doc["limits"]["triangles"])])
    source = ("\n".join(commands) + "\n").encode("ascii")
    require(len(source) <= COMMAND_LIMIT, "native source exceeds 4 MiB", "limit")
    return Graph(
        doc,
        params,
        formula_inputs,
        features,
        kinds,
        dependencies,
        reads,
        keys,
        products,
        owners,
        views,
        source,
        rebuilt,
        frozen,
    )


def edit(doc, changes):
    """Only local edits. IDs, kinds, library, roles, ordering dependencies and approvals are frozen."""
    check_keys(changes, "set features", where="edit")
    out = {**doc, "features": doc["features"].copy()}
    if "params" in doc:
        out["params"] = doc["params"].copy()
    for key in ("set", "features"):
        require(isinstance(changes.get(key, {}), dict), f"{key} must be an object")
    for name, value in changes.get("set", {}).items():
        require(name in out.get("params", {}), f"unknown parameter {name}", "reference")
        out["params"][name] = {**out["params"][name], "value": value}
    for key, delta in changes.get("features", {}).items():
        require(key in out["features"], f"unknown feature {key}", "reference")
        f = out["features"][key].copy()
        try:
            check_keys(delta, EDIT_KEYS, where=f"edit {key}")
            for attr, value in delta.items():
                if attr in ("args", "overrides", "light"):
                    require(isinstance(value, dict), f"expected {attr} object")
                    if attr == "light":
                        require("light" in f, "cannot add new light in a protected edit")
                    if attr == "overrides":
                        updates = f.get(attr, {}).copy()
                        for result, patch in value.items():
                            if patch is None:
                                require(
                                    result in updates, f"no override to release for {result}", "selection"
                                )
                                del updates[result]
                            else:
                                check_keys(patch, "mat mods", where="result override edit")
                                updates[result] = {**updates.get(result, {}), **patch}
                        value = updates
                    else:
                        value = {**f.get(attr, {}), **value}
                f[attr] = value
            out["features"][key] = f
        except Error as exc:
            raise exc.for_feature(key)
    return out
