"""Offline review assignment and scoring. The per-rater HTML contains no assignment key."""
import base64
import csv
import io
import json
import random
import re
import secrets
from collections import Counter, defaultdict
from statistics import mean

from common import (
    GATES,
    HERE,
    PROTOCOL,
    TOOLS,
    MiB,
    canonical,
    check,
    fresh_dir,
    identifier,
    load,
    read,
    save,
    sha,
)
from fixtures import fixture
from measure import case_dir, picture_files
from statistics_report import clustered, validate_run
from validate import png

CRITERIA = ("silhouette", "finish", "detail", "reference_likeness")
HEADER = ("pair_id", "criterion", "choice", "comment")
DETAIL = ("reduced", "master")


def criteria(motion):
    return CRITERIA+(("motion",) if motion else ())


def measured(root, route):
    data = load(root/"results.json")
    plan = validate_run(data)
    check(plan["review"] and route != "model" and route in plan["routes"]
          and set(plan["engines"]) == set(TOOLS), "need a paired image run made with --review")
    rows = {(r["brief"], r["tool"]): r for r in data["observations"]
            if r["route"] == route and r["trial"] == 1}
    for name, meta in plan["cases"].items():
        sheet = fixture(name, plan["size"][0])
        images = {}
        for tool in TOOLS:
            row = rows[name, tool]
            check(row["status"] == "ok", "failed first pair, do not substitute a later success")
            images[tool] = {}
            for file in picture_files(sheet):
                path = case_dir(root, name, route, 1, tool)/file
                check(path.resolve().is_relative_to(root.resolve()), "unexpected picture path")
                body = png(path, plan["size"])
                check(sha(body) == row["pictures"][file], "review image differs from frozen trial")
                images[tool][file] = body
        yield (dict(id=name, category=meta["category"], split=meta["split"], motion=meta["motion"],
                    reference=sheet["reference"], palette=[v[0] for v in sheet["swatches"].values()]),
               images)


def external(path, route, data=None):
    """Optional independently commissioned briefs, already rendered offline. No executable manifests."""
    if data is None:
        data = load(path)
    check(data["schema"] in ("joltcad.visual.v1", "joltcad.detail.v1") and data["route"] == route
          and 1 <= len(data["briefs"]) <= 100, "invalid visual study")
    detail = data["schema"] == "joltcad.detail.v1"
    root = path.resolve().parent
    for brief in data["briefs"]:
        name = identifier(brief["id"])
        identifier(brief["category"])
        check(brief["split"] in ("heldout", "development") and type(brief["motion"]) is bool
              and 1 <= len(brief["reference"]) <= 1000 and not re.search(
                  r"joltcad|blender|\b(?:tool|engine) [ab]\b", brief["reference"], flags=re.IGNORECASE),
              "expected a neutral design reference and split")
        if detail:
            check(not re.search(r"\b(master|reduced|lod|decimated)\b", brief["reference"], re.I),
                  "remove variant names from the reference")
        images = {}
        check(type(brief.get("reference_png", False)) is bool, "reference_png is a boolean")
        if brief.get("reference_png"):
            reference = root/"art"/name/"reference.png"
            check(reference.resolve().is_relative_to(root), "unexpected reference path")
            images["reference"] = png(reference, data["size"])
        for tool in DETAIL if detail else TOOLS:
            images[tool] = {}
            for file in picture_files({"rig": brief["motion"]}):
                p = root/"art"/name/tool/file
                check(p.resolve().is_relative_to(root), "unexpected art path")
                images[tool][file] = png(p, data["size"])
        yield dict(id=name, category=brief["category"], split=brief["split"], motion=brief["motion"],
                   reference=brief["reference"], palette=[]), images


def prepare(source, output, route, reviewers, seed, imported=False):
    check(route in ("native", "helper", "shared") and 1 <= reviewers <= 20, "invalid review options")
    rng = random.Random(seed if seed is not None else secrets.randbits(192))
    art, briefs, total, fingerprints = {}, {}, 0, set()
    study = load(source) if imported else None
    detail = imported and study["schema"] == "joltcad.detail.v1"
    labels = DETAIL if detail else TOOLS
    for meta, images in (external(source, route, study) if imported else measured(source, route)):
        name = meta["id"]
        check(name not in briefs, "duplicate brief")
        briefs[name] = meta
        art[name] = {}
        if "reference" in images:
            body = images["reference"]
            total += len(body)
            meta["reference_sha256"] = sha(body)
            art[name]["reference"] = base64.b64encode(body).decode("ascii")
        pair_hash = []
        for tool in labels:
            by_view = defaultdict(list)
            for file, body in images[tool].items():
                total += len(body)
                check(total <= 64*MiB and total*reviewers <= 512*MiB, "split this image study into smaller packets")
                by_view[file.split(".")[0].split("-")[0]].append(base64.b64encode(body).decode("ascii"))
            art[name][tool] = by_view
            pair_hash.append(sha(canonical(by_view)))
        digest = sha(canonical(sorted(pair_hash)))
        check(digest not in fingerprints, "identical pair reused as an independent brief")
        fingerprints.add(digest)
        meta["images_sha256"] = digest
    categories = {b["category"] for b in briefs.values()}
    primary = study.get("primary_category") if imported else None
    if imported and primary is None and len(categories) == 1:
        primary, = categories
    check(primary is None or primary in categories, "primary category absent from study")
    key = dict(schema="joltcad.ballots.v1", route=route, briefs=briefs, primary_category=primary,
               protocol_sha256=sha(canonical(PROTOCOL)),
               source="detail" if detail else "external" if imported else "pilot",
               reviewers=reviewers, assignments={})
    template = (HERE/"ballot.html").read_text(encoding="utf-8")
    private = fresh_dir(output/"private")
    # Randomized blocks of two keep either tool from consistently occupying the same side.
    def schedule(labels):
        output = []
        for _ in range((reviewers+1)//2):
            block = list(labels)
            rng.shuffle(block)
            output.extend(block)
        return output
    left_tool = {name: schedule(labels) for name in briefs}
    alias_a = {name: schedule(labels) for name in briefs}
    for i in range(reviewers):
        reviewer = f"packet-{i+1:02}"
        public = fresh_dir(output/"packets"/reviewer)
        order = list(briefs)
        rng.shuffle(order)
        pages = []
        with (public/"blank.csv").open("x", encoding="utf-8", newline="") as f:
            writer = csv.writer(f)
            writer.writerow(HEADER)
            for name in order:
                meta = briefs[name]
                pair = f"p{rng.getrandbits(80):020x}"
                check(pair not in key["assignments"], "pair ID collision")
                tools = sorted(labels, key=lambda t: t != left_tool[name][i])
                aliases = ["A" if t == alias_a[name][i] else "B" for t in tools]
                key["assignments"][pair] = dict(brief=name, reviewer=reviewer, identity=dict(zip(aliases, tools)))
                fields = criteria(meta["motion"])
                page = dict(id=pair, reference=meta["reference"], palette=meta["palette"], criteria=fields, fps=12)
                if "reference" in art[name]:
                    page["referenceImage"] = art[name]["reference"]
                for side, tool, alias in zip(("left", "right"), tools, aliases):
                    page[side] = dict(alias=alias, art=art[name][tool])
                pages.append(page)
                writer.writerows((pair, field, "", "") for field in fields)
        # The data element must not be closable by a comment or a reference containing markup.
        payload = json.dumps(pages, separators=(",", ":")).replace("<", "\\u003c").replace("&", "\\u0026")
        save(public/"review.html", template.replace("__PACKET__", payload))
    save(private/"key.json", key)
    return len(briefs)


def read_votes(key, ballots):
    assignments = key["assignments"]
    labels = DETAIL if key["source"] == "detail" else TOOLS
    expected = defaultdict(set)
    check(key["schema"] == "joltcad.ballots.v1" and key["protocol_sha256"] == sha(canonical(PROTOCOL))
          and 1 <= key["reviewers"] <= 20 and 1 <= len(key["briefs"]) <= 100
          and len(assignments) == key["reviewers"]*len(key["briefs"])
          and len(ballots) <= key["reviewers"], "bad private key, protocol or ballot count")
    check(key["primary_category"] is None or
          key["primary_category"] in {b["category"] for b in key["briefs"].values()},
          "unknown primary category")
    check(len({b["images_sha256"] for b in key["briefs"].values()}) == len(key["briefs"]),
          "repeated brief images")
    for pair, assignment in assignments.items():
        identifier(pair)
        name, reviewer = assignment["brief"], assignment["reviewer"]
        check(set(assignment["identity"]) == {"A", "B"} and
              set(assignment["identity"].values()) == set(labels), "invalid side key")
        expected[reviewer].update((pair, c) for c in criteria(key["briefs"][name]["motion"]))
    check(key["source"] in ("external", "pilot", "detail") and key["route"] in ("native", "shared", "helper"),
          "unknown review cohort")
    check(len(expected) == key["reviewers"] and all(
          Counter(assignments[pair]["brief"] for pair, field in items if field == "silhouette") ==
          Counter(key["briefs"].keys()) for items in expected.values()), "incomplete rating assignments")
    seen_reviewers, votes = set(), []
    for file in ballots:
        items, reviewers = set(), set()
        rows = csv.reader(io.StringIO(read(file, MiB).decode("utf-8-sig"), newline=""), strict=True)
        check(tuple(next(rows, ())) == HEADER, "bad ballot header")
        for row in rows:
            check(len(row) == 4, "bad ballot columns")
            pair, field, choice, comment = row
            check(pair in assignments and choice in ("A", "B", "tie") and len(comment) <= 500,
                  "unknown assignment, empty vote or long comment")
            a = assignments[pair]
            reviewer = a["reviewer"]
            check((pair, field) in expected[reviewer] and (pair, field) not in items, "invalid or duplicate vote")
            items.add((pair, field))
            reviewers.add(reviewer)
            winner = "tie" if choice == "tie" else a["identity"][choice]
            votes.append(dict(brief=a["brief"], criterion=field, winner=winner, comment=comment,
                              reviewer=reviewer))
        check(len(reviewers) == 1, "one independent review packet per file")
        reviewer = reviewers.pop()
        check(reviewer not in seen_reviewers and items == expected[reviewer], "replayed or incomplete packet")
        seen_reviewers.add(reviewer)
    return votes, len(seen_reviewers)


def score(key, ballots, independent=False):
    votes, n = read_votes(key, ballots)
    first, second = DETAIL if key["source"] == "detail" else TOOLS
    counts = defaultdict(Counter)
    for vote in votes:
        counts[vote["brief"], vote["criterion"]][vote["winner"]] += 1
    per_brief, groups = [], defaultdict(list)
    for name, meta in key["briefs"].items():
        for field in criteria(meta["motion"]):
            tally = counts[name, field]
            value = (tally[first]+.5*tally["tie"])/n if n else None
            per_brief.append(dict(brief=name, criterion=field,
                                  **{first: tally[first], "ties": tally["tie"], second: tally[second]}, mean=value))
            groups[meta["category"], meta["split"], field].append(value)
    summaries = []
    for (category, split, field), values in groups.items():
        ci = clustered(values) if n else None
        qualified = (independent and key["source"] == "external" and category == key["primary_category"]
                     and split == "heldout" and
                     field == GATES["primary"] and n >= GATES["min_reviewers"] and n == key["reviewers"]
                     and len(values) >= GATES["min_independent_briefs"] and ci is not None)
        preference = None
        if qualified:
            preference = first if ci[0] > .5 else (second if ci[1] < .5 else None)
        summaries.append(dict(category=category, split=split, criterion=field, briefs=len(values),
                              **{first+"_score": mean(values) if n else None}, clustered_95=ci,
                              primary_eligible=qualified, visual_preference=preference))
    return dict(route=key["route"], received=n, expected=key["reviewers"], independent_attested=independent,
                primary=GATES["primary"], primary_category=key["primary_category"],
                criteria=summaries, by_brief=per_brief,
                comments=[v for v in votes if v["comment"]], lead=None,
                scope="Blind visual preferences only. Engineering, resources and latency are separate gates.")
