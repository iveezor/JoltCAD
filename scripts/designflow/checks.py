"""Approve geometry by identity and measurement. Only compare immutable camera frames."""

from __future__ import annotations

import re

from .graph import edit
from .images import delta, strip
from .values import Error, check_keys, digest, items, require, string


def changed(a, b):
    return sorted(k for k in a.keys() | b.keys() if a.get(k) != b.get(k))


def direct(audit_a, audit_b):
    a, b = audit_a["parts"], audit_b["parts"]
    both = a.keys() & b.keys()
    return {
        "added": sorted(b.keys() - a.keys()),
        "removed": sorted(a.keys() - b.keys()),
        "geometry": sorted(n for n in both if a[n]["geometry"] != b[n]["geometry"]),
        "materials": sorted(
            n for n in both if (a[n]["material"], a[n]["finish"]) != (b[n]["material"], b[n]["finish"])
        ),
        "bindings": sorted(n for n in both if a[n]["joint"] != b[n]["joint"]),
    }


def touched(channels):
    return {k for values in channels.values() for k in values}


def changed_ids(left, right):
    keys = sorted(left.features)
    return [k for k in keys if left.products[k].source_hash != right.products[k].source_hash]


def related_lights(graph):
    return {
        key: [s for s in p.lines if s.startswith("light ")] for key, p in graph.products.items() if p.lights
    }


def names_for(graph, target):
    if isinstance(target, str) and target.startswith("@"):
        target = target[1:]
        require(target in graph.owners, f"missing exact object {target}", "selection")
        return [target]
    return graph.names(target)


def sides_of(part):
    lo, hi = part["bounds"]
    x = "left" if hi[0] <= 1e-7 else "right" if lo[0] >= -1e-7 else "center"
    y = "front" if hi[1] <= 1e-7 else "back" if lo[1] >= -1e-7 else "both"
    return x, y


def anchor(graph, audit, name):
    owner = graph.owners[name]
    members = sorted(graph.products[owner].materials)
    return digest([owner, graph.kinds[owner], name, members, sides_of(audit["parts"][name])])[:32]


def check_selections(graph, audit):
    for key, spec in graph.features.items():
        for name, override in spec.get("overrides", {}).items():
            if "anchor" in override:
                require(
                    name in graph.owners and anchor(graph, audit, name) == override["anchor"],
                    "selection side or membership changed, release and reconfirm the exact target",
                    "selection",
                    feature=key,
                    object=name,
                )


def protected(before, after, owner, channel):
    require(before == after, f"protected {channel} changed", "locked", feature=owner, channel=channel)


def scope_check(before, after, a, b, only):
    if only is None:
        return
    allow = set()
    ids = set()
    owners = set()
    for target in items(only, 1, 512, "only"):
        string(target)
        if target in before.products:
            ids.add(target)
            allow.update(before.products[target].materials)
            allow.update(after.products[target].materials)
        else:
            allow.update(names_for(before, target))
    owners.update(before.owners[n] for n in allow if n in before.owners)
    objects = touched(direct(a, b)) - allow
    if objects:
        first = sorted(objects)[0]
        raise Error(
            "scope",
            "edit changes results outside only",
            feature=before.owners.get(first) or after.owners[first],
            affected=sorted(objects)[:24],
            total=len(objects),
        )
    # A shared shader may be changed only when all of its consumers are in scope.
    for k in set(changed_ids(before, after)) | set(changed(before.features, after.features)):
        if k in ids or k in owners:
            continue
        if before.kinds[k] == "material":
            users = {n for table in (a, b) for n, p in table["parts"].items() if p["material"] == k}
            if users and users <= allow:
                continue
        raise Error("scope", "affected feature outside only", feature=k)
    for k in changed(related_lights(before), related_lights(after)):
        require(k in ids, "lighting change outside only", "scope", feature=k)
    for p in changed(before.doc.get("params", {}), after.doc.get("params", {})):
        users = before.users(p) | after.users(p)
        require(bool(users & (ids | owners)), f"unrelated parameter {p}", "scope", parameter=p)


def check_locks(root, graph, original, audit):
    for key in ("limits", "views", "lighting", "recipes", "units", "seed"):
        protected(root.doc.get(key), graph.doc.get(key), key, "approval")
    locks = graph.doc["limits"].get("locks", {})
    for name in locks.get("params", []):
        protected(root.doc["params"][name], graph.doc["params"][name], name, "parameter recipe")
        protected(root.params[name], graph.params[name], name, "parameter")
    for name in locks.get("features", []):
        protected(root.features[name], graph.features[name], name, "feature")
        protected(root.products[name].lines, graph.products[name].lines, name, "feature commands")
    for channel in ("materials", "joints"):
        for name in locks.get(channel, []):
            require(graph.products[name].lines, "locked resource is suppressed", "locked", feature=name)
            protected(root.products[name].lines, graph.products[name].lines, name, channel)
            field = "joint" if channel == "joints" else "material"

            def users(table):
                return {k for k, p in table["parts"].items() if p[field] == name}

            protected(users(original), users(audit), name, channel + " assignments")
    for channel in ("objects", "seams"):
        for target in locks.get(channel, []):
            names = root.names(target)
            protected(names, graph.names(target), target, channel + " membership")
            for name in names:
                a = original["parts"][name]
                b = audit["parts"][name]
                if channel == "objects":
                    for field in ("geometry", "material", "finish", "joint"):
                        protected(a[field], b[field], target, field)
                else:
                    require(a.get("seam_count"), f"{name} has no split-UV seam", "seam", feature=target)
                    protected(a["seams"], b.get("seams"), target, "seam locations")


def check_bounds(graph, audit):
    values, limits = graph.values, graph.doc["limits"]
    parts = audit["parts"]
    for target in limits.get("required", []):
        graph.names(target)
    for dim in limits.get("dimensions", []):
        target = dim["target"]
        boxes = [parts[n]["bounds"] for n in graph.names(target)]
        axis = "xyz".index(dim["axis"])
        length = max(b[1][axis] for b in boxes) - min(b[0][axis] for b in boxes)
        expected = values.length(dim["value"])
        tol = values.length(dim["tolerance"])
        require(
            abs(length - expected) <= tol,
            "approved dimension exceeded",
            "dimension",
            feature=target,
            actual_m=length,
            expected_m=expected,
            tolerance_m=tol,
        )
    for zone in limits.get("keep_out", []):
        lower, upper = values.vector(zone["min"]), values.vector(zone["max"])
        ignore = {n for target in zone.get("exclude", []) for n in graph.names(target)}
        for key, obj in parts.items():
            minimum, maximum = obj["bounds"]
            require(
                key in ignore or any(a >= d or b <= c for a, b, c, d in zip(minimum, maximum, lower, upper)),
                "world bounds enter a keep-out",
                "keep_out",
                feature=obj["owner"],
                object=key,
                zone=zone["id"],
            )


def footprint(engine, before, after, view, names):
    p = engine.mask(before, view, names)
    q = engine.mask(after, view, names)
    return bytes(x | y for x, y in zip(p, q))


def check_views(engine, asset, root, graph, original, audit):
    limits = graph.doc["limits"]
    refs = limits.get("references", {})
    for q in limits.get("quality", []):
        view = q["view"]
        target = q.get("target")
        if "min_tris" in q:
            n = sum(audit["parts"][k]["tris"] for k in graph.names(target))
            require(
                n >= q["min_tris"],
                "minimum feature detail not met",
                "quality",
                view=view,
                feature=target,
                tris=n,
                minimum=q["min_tris"],
            )
        if "min_pixels" in q:
            n = sum(engine.mask(graph, view, graph.names(target)))
            require(
                n >= q["min_pixels"],
                "feature visibility below approved minimum",
                "quality",
                view=view,
                feature=target,
                pixels=n,
                minimum=q["min_pixels"],
            )
        if "max_changed" in q or "max_rgb" in q:
            a = asset(q["reference"]) if "reference" in q else engine.render(root, view)
            diff, _ = delta(a, engine.render(graph, view))
            require(
                diff["pixels"] <= q.get("max_changed", 2097152) and diff["mean_rgb"] <= q.get("max_rgb", 255),
                "fixed-view change exceeds approval",
                "quality",
                view=view,
                difference=diff,
            )
    for rule in limits.get("masks", []):
        key = rule["image"]
        view = refs[key]["view"]
        raw = asset(key).data
        mask = bytes(
            raw[i] > 127 or raw[i + 1] > 127 or raw[i + 2] > 127 for i in range(0, len(raw), 3)
        )
        require(any(mask), f"mask {key} is empty", "mask")
        if rule.get("mode") == "direct":
            names = touched(direct(original, audit))
            direct_pixels = footprint(engine, root, graph, view, names)
            n = sum(i & j for i, j in zip(mask, direct_pixels))
        else:
            diff, _ = delta(
                engine.render(root, view), engine.render(graph, view), rule.get("threshold", 8), mask
            )
            n = diff["pixels"]
        require(
            n <= rule.get("pixels", 0),
            "protected reference mask changed",
            "mask",
            image=key,
            view=view,
            pixels=n,
        )


def check_reduction(engine, before, graph, previous, audit):
    """A cheap simplification may not erase a previously visible feature."""
    reduced = {
        p["owner"] for name, p in previous["parts"].items() if audit["parts"][name]["tris"] < p["tris"]
    }
    # Bound render work. Larger simplifications should be split into separately
    # reviewed proposals, not accepted on a combined silhouette score.
    require(
        len(reduced) <= 16,
        "split reductions into at most 16 affected features per proposal",
        "limit",
        total=len(reduced),
    )
    for key in sorted(reduced):
        for view in graph.cameras:
            old = sum(engine.mask(before, view, before.names(key)))
            if old:
                new = sum(engine.mask(graph, view, graph.names(key)))
                require(
                    new > 0,
                    "reduction hides a previously visible feature",
                    "hidden",
                    feature=key,
                    view=view,
                    old_pixels=old,
                )


def validate(engine, asset, graph, root=None, before=None, only=None, proposal=False):
    root = root or graph
    audit = engine.audit(graph)
    original = engine.audit(root)
    check_selections(graph, audit)
    if before is not None:
        previous = engine.audit(before)
        scope_check(before, graph, previous, audit, only)
        if proposal:
            lost = sorted(before.owners.keys() - graph.owners.keys())
            require(
                not lost,
                "a proposal cannot remove or suppress existing geometry",
                "hidden",
                affected=lost[:24],
                total=len(lost),
            )
    check_locks(root, graph, original, audit)
    check_bounds(graph, audit)
    check_views(engine, asset, root, graph, original, audit)
    if proposal:
        check_reduction(engine, before, graph, previous, audit)
    return audit


def review(engine, left, right, view, split=False, sheet=False, crop=None, role=None):
    a, b = engine.render(left, view), engine.render(right, view)
    diff, delta_image = delta(a, b, paint=sheet)
    frames = [a, b, delta_image]
    if split:
        channels = direct(engine.audit(left), engine.audit(right))
        names = touched(channels)
        emitters = changed(related_lights(left), related_lights(right))
        for owner in emitters:
            names.update(left.products[owner].materials)
            names.update(right.products[owner].materials)
        mask = footprint(engine, left, right, view, names)
        outside = bytes(1 - x for x in mask)
        spill, spill_image = delta(a, b, region=outside, paint=sheet)
        diff.update(
            outside=spill,
            inside_pixels=diff["pixels"] - spill["pixels"],
            direct_counts={k: len(ns) for k, ns in channels.items()},
            emitters=emitters,
        )
        if role is not None:
            string(role)
            targets = {
                n for g in (left, right) for n, k in g.owners.items() if g.features[k].get("role") == role
            }
            require(targets, f"no geometry with role {role}", "selection")
            role_mask = footprint(engine, left, right, view, targets)
            region = bytes(x & y for x, y in zip(role_mask, outside))
            role_spill, spill_image = delta(a, b, region=region, paint=sheet)
            diff["outside_on"] = {"role": role, **role_spill}
        frames.append(spill_image)
    if sheet:
        return diff, strip([frame.crop(crop) if crop else frame.small() for frame in frames])
    return diff, None


STOP = {
    "a",
    "an",
    "and",
    "the",
    "of",
    "on",
    "in",
    "at",
    "to",
    "only",
    "edit",
    "change",
    "select",
    "please",
    "that",
    "with",
}
SIDES = {"left", "right", "front", "back"}


def tokens(text):
    return set(re.findall("[a-z0-9]+", text.lower())) - STOP


def candidates(graph, audit, query, rev):
    want = tokens(string(query, 200))
    require(want, "selection needs an ID or descriptive words", "selection")
    sides, words = want & SIDES, want - SIDES
    require(
        not ({"left", "right"} <= sides or {"front", "back"} <= sides),
        "select one side at a time",
        "selection",
    )
    result = []
    for key, spec in sorted(graph.features.items()):
        product = graph.products[key]
        if not product.materials:
            continue
        fields = [
            key,
            graph.kinds[key],
            spec.get("label", ""),
            spec.get("role", ""),
            *spec.get("tags", []),
            *set(product.materials.values()),
        ]
        matched = words & tokens(" ".join(fields))
        if words and not matched:
            continue
        groups = {}
        for name in product.materials:
            x, y = sides_of(audit["parts"][name])
            if not sides <= {x, y}:
                continue
            # Offer mirrored alternatives separately, even when the query omits the side.
            label = x if "x" in spec.get("mirror", "") or sides else "whole"
            groups.setdefault(label, []).append(name)
        for side, names in sorted(groups.items()):
            names.sort()
            score = round((len(matched) + len(sides)) / len(want), 4)
            result.append(
                {
                    "id": key,
                    "kind": graph.kinds[key],
                    "label": spec.get("label", key),
                    "side": side,
                    "score": score,
                    "names": names,
                    "token": digest([rev, query, key, names, product.source_hash])[:32],
                }
            )
    result.sort(key=lambda r: (-r["score"], r["id"], r["side"]))
    return result


def apply_selection(graph, audit, req, rev):
    chosen = next(
        (
            c
            for c in candidates(graph, audit, req["query"], rev)
            if c["token"] == req["token"] and c["names"] == req["names"]
        ),
        None,
    )
    require(chosen, "confirm the exact returned token and list of native names on this revision", "selection")
    patch = req["patch"]
    check_keys(patch, "mat mods", where="selection edit")
    key = chosen["id"]
    updates = {n: patch for n in chosen["names"]}
    doc = edit(graph.doc, {"features": {key: {"overrides": updates}}})
    for name in chosen["names"]:
        doc["features"][key]["overrides"][name]["anchor"] = anchor(graph, audit, name)
    return doc, ["@" + n for n in chosen["names"]]
