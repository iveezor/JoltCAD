"""One local, bounded JSON request session with revision-pinned proposals and review."""

from __future__ import annotations

from collections import OrderedDict
from pathlib import Path
from time import perf_counter

from . import checks
from .graph import SCHEMA, compile_graph, edit, migrate
from .images import decode
from .store import Store, apply_delta, summary, three_way
from .values import Error, check_keys, count, digest, encoded, identifier, items, parse, plain, require

# allowed, required. All writes also take a parent revision. Output paths are CLI-only.
OPS = {
    "status": ("", ""),
    "context": ("", ""),
    "features": ("start limit", ""),
    "inspect": ("id start limit", "id"),
    "resolve": ("query start limit", "query"),
    "verify": ("", ""),
    "refs": ("", ""),
    "history": ("start limit", ""),
    "diff": ("other start limit view", "other"),
    "preview": ("view mask compare crop token role", "view"),
    "export": ("format token asset base", "format"),
    "edit": ("changes steps only review", ""),
    "apply": ("query token names patch review", "query token names patch"),
    "propose": ("options sweep goal retries auto_repair only keep", ""),
    "accept": ("token as review", "token"),
    "branch": ("name", "name"),
    "checkpoint": ("name approved", "name"),
    "merge": ("other review", "other"),
    "undo": ("review", ""),
    "redo": ("review", ""),
    "restore": ("other review", "other"),
}
WRITES = {"edit", "apply", "propose", "accept", "branch", "checkpoint", "merge", "restore", "undo", "redo"}
SCHEMA["operations"] = {
    k: {"fields": a.split(), "required": b.split() + (["rev"] if k in WRITES else [])}
    for k, (a, b) in OPS.items()
}
SCHEMA["transport"] = ["batch", "metrics", "schema"]
SCHEMA["common"] = ["op", "branch", "rev", "at (read only)", "usage"]


def page(req, seq, default=16):
    start = count(req.get("start", 0), 0, 65536)
    size = count(req.get("limit", default), 1, 64)
    result = {"total": len(seq), "items": seq[start : start + size]}
    if start + size < len(seq):
        result["next"] = start + size
    return result


def initialize(path, doc, engine, assets):
    doc = migrate(doc)
    refs = doc.get("limits", {}).get("references", {})
    require(
        isinstance(refs, dict) and refs.keys() == assets.keys(),
        "supply every reference exactly once with --asset ID=FILE",
        "reference",
    )
    require(sum(map(len, assets.values())) <= 16 << 20, "reference images exceed 16 MiB", "limit")
    for name, data in assets.items():
        ref = refs[name]
        require(
            isinstance(ref, dict) and ref.get("sha256", digest(data)) == digest(data),
            f"reference digest mismatch for {name}",
            "reference",
        )
        ref["sha256"] = digest(data)
    graph = compile_graph(doc)
    for name, data in assets.items():
        frame = decode(data)
        require(
            [frame.w, frame.h] == doc["views"][refs[name]["view"]]["size"],
            f"reference {name} does not match its fixed view",
            "view",
        )
    audit = checks.validate(engine, lambda key: decode(assets[key]), graph)
    rev = Store.create(path, doc, audit, assets)
    return {
        "branch": "main",
        "rev": rev,
        "source_bytes": len(graph.source),
        "features": len(graph.features),
        **summary(audit),
    }


def changes_report(a, b):
    return {
        "changed": checks.changed_ids(a, b),
        "parameters": checks.changed(a.doc.get("params", {}), b.doc.get("params", {})),
        "definitions": checks.changed(a.features, b.features),
    }


def transition(before, request):
    require(("changes" in request) != ("steps" in request), "edit takes changes or steps")
    steps = items(request["steps"], 1, 32, "steps") if "steps" in request else [request["changes"]]
    doc = before.doc
    for step in steps:
        doc = edit(doc, step)
    return compile_graph(doc, before)


def restrict_repair(error, patch, base, candidate):
    """A caller may suggest fixes, but may not rewrite unrelated successful work on retry."""
    check_keys(patch, "set features", where="repair")
    p = error.get("parameter")
    name = error.get("feature")
    require(name or p, "the failure did not identify a local repair target", "repair")
    allowed, params = set(), set()
    if name:
        owner = base.owners.get(name, name)
        allowed.add(owner)
        for g in (base, candidate):
            if g and owner in g.reads:
                params.update(g.reads[owner])
    if p:
        params.add(p)
    require(
        set(patch.get("features", {})) <= allowed and set(patch.get("set", {})) <= params,
        "repair can touch only the failed feature or its input",
        "repair",
        feature=name,
        parameter=p,
    )
    # A shared input may not silently redo unrelated, already-successful features.
    for key in patch.get("set", {}):
        if name:
            require(
                all(g.users(key) <= allowed for g in (base, candidate) if g),
                f"repair input {key} is shared",
                "repair",
            )


def alternatives(req, graph):
    require(("sweep" in req) != ("options" in req), "supply options or one bounded sweep")
    if "options" in req:
        return items(req["options"], 1, 8, "alternatives")
    sweep = req["sweep"]
    check_keys(sweep, "param from to steps", "param from to steps", "sweep")
    key = identifier(sweep["param"])
    require(key in graph.params, "unknown sweep parameter", "reference")
    kind = graph.doc["params"][key]["type"]
    suffix = {"length": "m", "angle": "deg", "time": "s", "count": "", "scalar": ""}
    require(kind in suffix, "sweep requires a numeric parameter", "unit")
    start, end = (graph.values.number(sweep[k], kind) for k in ("from", "to"))
    n = count(sweep["steps"], 2, 8, "sweep samples")
    require(
        start != end and (kind != "count" or abs(start - end) >= n - 1),
        "sweep must produce distinct values",
        "range",
    )
    options = []
    for i in range(n):
        x = start + (end - start) * i / (n - 1)
        value = (
            f"{x:.12g}{suffix[kind]}" if suffix[kind] else round(x) if kind == "count" else float(f"{x:.12g}")
        )
        options.append({"name": f"draft{i + 1}", "changes": {"set": {key: value}}})
    return options


def repair_patch(reason, changes, graph):
    """Only use explicit feasible bounds. Never relax a gate or guess an unrelated change."""
    if reason["code"] == "range" and "limit" in reason:
        param = reason["parameter"]
        if param in changes.get("set", {}):
            return {"set": {param: reason["limit"]}}
    if reason["code"] == "bevel" and "max_exclusive_m" in reason:
        name = reason["feature"]
        if graph.kinds[name] == "box" and "bevel" in changes.get("features", {}).get(name, {}).get(
            "args", {}
        ):
            radius = format(reason["max_exclusive_m"] * 0.95, ".10g") + "m"
            return {"features": {name: {"args": {"bevel": radius}}}}
    return None


class Session:
    def __init__(self, path, engine):
        self.store = Store(path)
        self.engine = engine
        self.initial_starts, self.initial_hits = engine.starts, engine.hits
        self.graphs = OrderedDict()
        try:
            self.root = self.store.root()
        except BaseException:
            self.store.close()
            raise
        self.started = perf_counter()
        self.totals = {
            "round_trips": 0,
            "input_bytes": 0,
            "output_bytes": 0,
            "image_bytes": 0,
            "image_pixels": 0,
            "retries": 0,
            "failures": 0,
            "accepted": [],
            "provider": None,
            "provider_samples": 0,
            "request_ms": 0.0,
        }
        self.artifact = None

    def close(self):
        self.store.close()

    def remember(self, rev, graph):
        self.graphs[rev] = graph
        self.graphs.move_to_end(rev)
        if len(self.graphs) > 6:
            self.graphs.popitem(last=False)
        return graph

    def graph(self, rev):
        if rev in self.graphs:
            self.graphs.move_to_end(rev)
            return self.graphs[rev]
        doc = self.store.load(rev)
        graph = compile_graph(doc, next(reversed(self.graphs.values()), None))
        stats = parse(self.store.row(rev)["summary"])
        require(
            stats["source"] == digest(graph.source),
            "compiler output differs from approved source, review a fresh import",
            "history",
        )
        return self.remember(rev, graph)

    def asset(self, name, raw=False):
        data = self.store.asset(name)
        ref = self.graph(self.root).doc["limits"]["references"][name]
        require(digest(data) == ref["sha256"], "embedded image digest mismatch", "reference")
        return data if raw else decode(data)

    def audit(self, rev, graph):
        audit = self.engine.audit(graph)
        require(
            summary(audit) == parse(self.store.row(rev)["summary"]),
            "native geometry or materials differ from recorded revision",
            "history",
        )
        return audit

    def validate(self, graph, before, only=None, proposal=False):
        root = self.graph(self.root)
        self.audit(self.root, root)
        return checks.validate(self.engine, self.asset, graph, root, before, only, proposal)

    def review(self, before, after, req):
        result = {}
        for spec in items(req.get("review", []), 0, 4, "review views"):
            if isinstance(spec, str):
                spec = {"view": spec}
            check_keys(spec, "view role", "view", "review view")
            view = identifier(spec["view"])
            result[view] = checks.review(self.engine, before, after, view, True, role=spec.get("role"))[0]
        return result

    def save(self, req, branch, rev, before, graph, kind, only=None, origin=None, new_branch=None):
        require(
            kind in ("restore", "undo", "redo", "merge") or graph.doc != before.doc,
            "no changes to record",
            "empty",
        )
        audit = self.validate(graph, before, only, kind in ("accept", "propose"))
        diff = self.review(before, graph, req)
        new = self.store.commit(branch, rev, before, graph, audit, kind, origin, new_branch)
        self.remember(new, graph)
        self.totals["accepted"].append(new)
        return {
            "branch": new_branch or branch,
            "rev": new,
            "parent": rev,
            "triangles": audit["triangles"],
            "rebuilt": graph.rebuilt,
            **changes_report(before, graph),
            **({"views": diff} if diff else {}),
        }

    def propose(self, req, branch, rev, before):
        opts = alternatives(req, before)
        goal = req.get("goal", "difference")
        require(goal in ("difference", "triangles", "first"), "unknown proposal goal")
        retries = count(req.get("retries", 1), 0, 2, "retries")
        auto = req.get("auto_repair", False)
        require(type(auto) is bool, "auto_repair must be boolean")
        old_tris = self.engine.audit(before)["triangles"]
        attempts, best, names = [], None, set()
        for index, opt in enumerate(opts):
            check_keys(opt, "name changes repairs", "name changes", "alternative")
            name = identifier(opt["name"])
            require(name not in names, "duplicate alternative")
            names.add(name)
            repairs = items(opt.get("repairs", []), 0, 2, "repairs")
            doc, candidate, failure, staging = before.doc, None, None, {}
            for i in range(retries + 1):
                if i == 0:
                    patch = opt["changes"]
                elif i <= len(repairs):
                    patch = repairs[i - 1]
                else:
                    patch = repair_patch(failure, opt["changes"], before) if auto else None
                    if patch is None:
                        break
                attempt = {"name": name, "attempt": i + 1}
                if "sweep" in req or i:
                    attempt["patch"] = patch
                attempts.append(attempt)
                try:
                    if i:
                        restrict_repair(failure, patch, before, candidate)
                        self.totals["retries"] += 1
                    doc = edit(doc, patch)
                    candidate = compile_graph(doc, candidate or before, staging)
                    require(candidate.source != before.source, "no native changes", "empty")
                    audit = self.validate(candidate, before, req.get("only"), True)
                    views = {
                        view: checks.review(self.engine, before, candidate, view)[0]
                        for view in before.cameras
                    }
                    cost = sum(v["mean_rgb"] for v in views.values())
                    tris = audit["triangles"]
                    key = {"difference": (cost, tris), "triangles": (tris, cost), "first": (index,)}[goal]
                    attempt.update(
                        views=views,
                        triangles=tris,
                        delta_tris=tris - old_tris,
                        changed=checks.changed_ids(before, candidate),
                        regenerated=candidate.rebuilt,
                    )
                    if best is None or key < best[0]:
                        best = (key, name, candidate)
                    break
                except Error as exc:
                    failure = exc.detail
                    attempt["failure"] = failure
                    if failure["code"] == "repair" or not (
                        failure.get("feature") or failure.get("parameter")
                    ):
                        break
        result = {"branch": branch, "rev": rev, "goal": goal, "options": attempts, "winner": None}
        if best:
            _, name, winner = best
            result["winner"] = name
            if "keep" in req:
                result["kept"] = self.save(
                    req,
                    branch,
                    rev,
                    before,
                    winner,
                    "propose",
                    req.get("only"),
                    new_branch=identifier(req["keep"]),
                )
            else:
                result["token"] = self.store.keep_draft(branch, rev, before, winner, req.get("only"), name)
        else:
            result["unresolved"] = sorted({a["failure"]["code"] for a in attempts})
        return result

    def render(self, graph, req):
        view = identifier(req["view"])
        crop = req.get("crop")
        require(crop is not None or "crop" not in req, "expected a crop rectangle")
        if "compare" in req:
            require("mask" not in req, "mask and compare are separate views")
            other = self.graph(self.store.resolve(req["compare"]))
            info, image = checks.review(self.engine, other, graph, view, True, True, crop, req.get("role"))
        else:
            require("role" not in req, "spill by role requires a comparison")
            info, image = {}, self.engine.render(graph, view)
            if "mask" in req:
                targets = items(req["mask"], 1, 512, "mask")
                names = {n for target in targets for n in checks.names_for(graph, target)}
                mask = self.engine.mask(graph, view, names)
                info = {"selected": len(names), "visible_pixels": sum(mask)}
                image = image.highlight(mask)
            image = image.crop(crop) if crop is not None else image.small()
        self.artifact = (".png", image.png())
        self.totals["image_pixels"] += image.w * image.h
        return {"view": view, "size": [image.w, image.h], **info}

    def export(self, graph, req):
        fmt = req["format"]
        require(fmt in ("jolt", "forge", "glb", "json", "png"), "unknown export format")
        require("asset" not in req or fmt == "png", "asset is for PNG export")
        info = {}
        if "base" in req:
            require(fmt == "jolt", "base is for a native .jolt edit batch")
            base_rev = self.store.resolve(req["base"])
            base = self.graph(base_rev)
            self.audit(base_rev, base)
            data, info = self.engine.patch(base, graph)
            info["base"] = base_rev
        elif fmt == "json":
            data = encoded(graph.doc) + b"\n"
        elif fmt == "jolt":
            data = graph.source
        elif fmt == "png":
            data = self.asset(identifier(req.get("asset")), raw=True)
        else:
            data = self.engine.build(graph, fmt)
        self.artifact = ("." + fmt, data)
        return {"bytes": len(data), "sha256": digest(data), **info}

    def dispatch(self, req):
        require(isinstance(req, dict) and isinstance(req.get("op"), str), "request must specify op")
        op = req["op"]
        if op == "metrics":
            check_keys(req, "op")
            return self.metrics()
        if op == "schema":
            check_keys(req, "op")
            return SCHEMA
        if op == "batch":
            check_keys(req, "op requests", "requests", "batch")
            results = []
            for raw in items(req["requests"], 1, 16, "batch"):
                try:
                    require(
                        isinstance(raw, dict) and raw.get("op") not in ("batch", "preview", "export"),
                        "batch accepts only non-artifact, non-nested operations",
                    )
                    sub = raw.copy()
                    if sub.get("rev") == "$prev":
                        require(results and "rev" in results[-1], "missing previous revision")
                        sub["rev"] = results[-1]["rev"]
                    results.append(self.dispatch(sub))
                except Error as exc:
                    return {"ok": False, "completed": results, "stopped": len(results), "error": exc.detail}
            return {"completed": results}
        require(op in OPS, f"unknown operation {op}")
        allowed, mandatory = OPS[op]
        check_keys(
            req,
            "op branch rev " + ("" if op in WRITES else "at ") + allowed,
            mandatory + (" rev" if op in WRITES else ""),
            op,
        )
        if "only" in req:
            items(req["only"], 1, 512, "only")
        if "as" in req:
            identifier(req["as"])
        branch = req.get("branch", "main")
        if "rev" in req:
            require(isinstance(req["rev"], str), "expected a parent revision")
        head = self.store.head(branch, req.get("rev"))
        rev = self.store.resolve(req["at"]) if "at" in req else head
        base = {"branch": branch, "rev": rev}
        if op == "refs":
            return {**base, **self.store.refs()}
        if op == "history":
            return {
                **base,
                **self.store.history(rev, count(req.get("start", 0)), count(req.get("limit", 8), 1, 64)),
            }
        graph = self.graph(rev)
        if op == "status":
            return {
                **base,
                "root": self.root,
                "source_bytes": len(graph.source),
                "features": len(graph.features),
                "params": len(graph.params),
                "views": sorted(graph.cameras),
                **parse(self.store.row(rev)["summary"]),
            }
        if op == "context":
            return {
                **base,
                "limits": graph.doc["limits"],
                "units": graph.values.unit,
                "views": graph.doc["views"],
                "params": graph.doc.get("params", {}),
                "recipes": {k: r["sha256"] for k, r in graph.doc.get("recipes", {}).items()},
            }
        if op == "features":
            records = [
                {
                    "id": k,
                    "kind": f["kind"],
                    "label": f.get("label", k),
                    "role": f.get("role"),
                    "objects": len(graph.products[k].materials),
                    "suppressed": f.get("suppressed", False),
                }
                for k, f in sorted(graph.features.items())
            ]
            return {**base, **page(req, records)}
        if op == "inspect":
            k = identifier(req["id"])
            if k in graph.params and k not in graph.features:
                return {
                    **base,
                    "definition": graph.doc["params"][k],
                    "evaluated": plain(graph.params[k]),
                    "inputs": sorted(graph.formula_inputs[k]),
                    **page(req, sorted(graph.users(k))),
                }
            require(k in graph.features, "unknown feature")
            product = graph.products[k]
            audit = self.audit(rev, graph)
            return {
                **base,
                "definition": graph.features[k],
                "inputs": sorted(graph.reads[k]),
                "dependencies": graph.dependencies[k],
                "source": product.source_hash,
                "command_bytes": product.nbytes,
                **page(req, [{"name": n, **audit["parts"][n]} for n in sorted(product.materials)]),
            }
        if op == "verify":
            require(self.store.load(rev) == graph.doc, "revision changed on disk", "history")
            audit = self.audit(rev, graph)
            for key in graph.doc["limits"].get("references", {}):
                self.asset(key)
            self.validate(graph, graph)
            return {**base, "checked": True, **summary(audit)}
        if op == "resolve":
            records = checks.candidates(graph, self.audit(rev, graph), req["query"], rev)
            ambiguous = len(records) > 1 and records[0]["score"] == records[1]["score"]
            return {**base, "ambiguous": ambiguous, **page(req, records, 4)}
        if op == "diff":
            other = self.graph(self.store.resolve(req["other"]))
            result = changes_report(graph, other)
            fields = checks.direct(self.audit(rev, graph), self.engine.audit(other))
            objects = [
                {"name": n, "channels": [k for k, ns in fields.items() if n in ns]}
                for n in sorted(checks.touched(fields))
            ]
            if "view" in req:
                result["view"] = checks.review(self.engine, graph, other, req["view"], True)[0]
            return {**base, **result, **page(req, objects)}
        if op in ("export", "preview", "accept"):
            if "token" in req:
                record = self.store.draft(req["token"], branch, rev)
                target = compile_graph(apply_delta(graph.doc, record["delta"]), graph)
                require(digest(target.source) == record["source"], "draft source drifted", "draft")
                if op == "accept":
                    return self.save(
                        req, branch, rev, graph, target, op, record["only"], new_branch=req.get("as")
                    )
                self.validate(target, graph, record["only"], True)
                graph = target
                base["token"] = req["token"]
            else:
                self.audit(rev, graph)
            info = self.export(graph, req) if op == "export" else self.render(graph, req)
            return {**base, **info}
        if op in ("branch", "checkpoint"):
            if req.get("approved"):
                self.validate(graph, graph)
            self.store.mark(branch, rev, rev, req["name"], op, req.get("approved", False))
            return {**base, op: req["name"]}
        if op == "propose":
            return self.propose(req, branch, rev, graph)
        if op == "edit":
            candidate = transition(graph, req)
            return self.save(req, branch, rev, graph, candidate, op, req.get("only"))
        if op == "apply":
            doc, only = checks.apply_selection(graph, self.audit(rev, graph), req, rev)
            return self.save(req, branch, rev, graph, compile_graph(doc, graph), op, only)
        if op in ("undo", "redo"):
            origin = self.store.travel_target(branch, rev, op)
        else:
            origin = self.store.resolve(req["other"])
        target = self.graph(origin)
        doc = target.doc
        if op == "merge":
            base_rev = self.store.common(rev, origin)
            ancestor = self.graph(base_rev)
            doc = three_way(ancestor.doc, graph.doc, doc)
            overlap = set(checks.changed_ids(ancestor, graph)) & set(checks.changed_ids(ancestor, target))
            conflicts = sorted(k for k in overlap if graph.products[k].lines != target.products[k].lines)
            require(
                not conflicts,
                "different inputs modified the same native features",
                "conflict",
                affected=conflicts[:32],
                total=len(conflicts),
            )
        return self.save(req, branch, rev, graph, compile_graph(doc, graph), op, origin=origin)

    def metrics(self):
        files = Path(__file__).resolve().parent
        helper_bytes = (
            sum(p.stat().st_size for p in files.glob("*.py"))
            + (files.parent / "designflow.py").stat().st_size
        )
        return {
            **self.totals,
            "wall_ms": round(1000 * (perf_counter() - self.started), 3),
            "request_ms": round(self.totals["request_ms"], 3),
            "native_starts": self.engine.starts - self.initial_starts,
            "cache_hits": self.engine.hits - self.initial_hits,
            "setup": {"helper_bytes": helper_bytes, "schema_bytes": len(encoded(SCHEMA))},
        }

    def handle(self, req, input_bytes=None):
        self.artifact = None
        self.engine.reset_budget()
        begin = perf_counter()
        self.totals["round_trips"] += 1
        self.totals["input_bytes"] += input_bytes if input_bytes is not None else len(encoded(req)) + 1
        try:
            require(isinstance(req, dict), "expected a JSON object")
            if "usage" in req:
                req = req.copy()
                usage = req.pop("usage")
                fields = "input_tokens output_tokens image_tokens setup_tokens"
                check_keys(usage, fields, fields, "provider usage")
                for n in usage.values():
                    count(n, 0, 10**9, "reported tokens")
                previous = self.totals["provider"] or {}
                self.totals["provider"] = {k: v + previous.get(k, 0) for k, v in usage.items()}
                self.totals["provider_samples"] += 1
            result = {"ok": True, **self.dispatch(req)}
            if not result["ok"]:
                self.totals["failures"] += 1
            if self.artifact and self.artifact[0] == ".png":
                self.totals["image_bytes"] += len(self.artifact[1])
        except Error as exc:
            self.totals["failures"] += 1
            result = {"ok": False, "error": exc.detail}
        finally:
            self.totals["request_ms"] += round((perf_counter() - begin) * 1000, 3)
        self.totals["output_bytes"] += len(encoded(result)) + 1
        return result
