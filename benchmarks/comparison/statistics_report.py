"""Clock attribution, paired summaries, engineering checks and regression gates."""
import math
import random
from collections import defaultdict
from statistics import mean, median

from common import (
    GATES,
    LIMIT,
    PROTOCOL,
    TOOLS,
    canonical,
    check,
    decode,
    identifier,
    number,
    read,
    sha,
)
from fixtures import BUILDERS, fixture, jolt
from measure import CLOCKS, HELPERS

RESOURCES = ("peak_ram_bytes", "reopen_ram_bytes", "peak_vram_bytes", "disk_write_bytes", "output_bytes",
             "tokens_per_accepted_asset")
WARM = ("reopen_ns", "commit_ns", "export_ns", "allocations", "allocated_bytes")
ENDPOINTS = dict(zip(CLOCKS, (("prompt", "first_useful_preview"), ("edit_requested", "accepted_revision"),
                              ("generator", "portable_model"), ("generator", "finished_image"))))


def distribution(samples, *, signed=False):
    values = sorted((v if signed else number(v, "sample")) for v in samples if v is not None)
    n = len(values)
    return dict(n=n, median=median(values) if n else None, max=values[-1] if n else None,
                p95=values[math.ceil(.95*n)-1] if n >= GATES["p95_min_successes"] else None)


def wilson(successes, count):
    if not count:
        return None
    z = 1.95996398454
    p, z2 = successes/count, z*z/count
    center = (p+z2/2)/(1+z2)
    half = z*math.sqrt((p*(1-p)+z2/4)/count)/(1+z2)
    return [max(0., center-half), min(1., center+half)]


def clustered(brief_means):
    """The caller supplies one number per independent brief, never one per frame or ballot."""
    n = len(brief_means)
    if n < 2:
        return None
    rng = random.Random(GATES["bootstrap_seed"])
    draws = GATES["bootstrap_draws"]
    samples = sorted(sum(rng.choices(brief_means, k=n))/n for _ in range(draws))
    tail = (1-GATES["confidence"])/2
    return [samples[int(draws*tail)], samples[math.ceil(draws*(1-tail))-1]]


def summary(rows):
    good = [r for r in rows if r["status"] == "ok"]
    failed = [r for r in rows if r["status"] != "ok"]
    timings = {}
    for name in CLOCKS:
        stats = distribution(r["clocks_ms"][name] for r in good)
        stats.update(missing=len(good)-stats["n"], excluded_failed_runs=len(failed))
        timings[name] = stats
    return dict(successes=len(good), failed=len(failed), timeouts=sum(r["status"] == "timeout" for r in rows),
                pass_rate=len(good)/len(rows), pass_rate_wilson95=wilson(len(good), len(rows)),
                clocks_ms=timings,
                activity={field: distribution(r.get(field) for r in rows)
                          for field in ("queue_ms", "remote_ms", "remote_calls", "cache_hits",
                                        "edits", "manual_fixes", "retries")},
                failures=[dict(run=r.get("id", r.get("trial")), status=r["status"],
                               reason=r.get("error", "unspecified")) for r in failed])


def traces(data):
    """Read opt-in external endpoint traces. Neither a prompt nor a model is ever executed."""
    def counter(value, label):
        check(type(value) is int, f"expected integer {label}")
        return number(value, label)

    check(data["schema"] == "joltcad.clocks.v1" and 0 < len(data["observations"]) <= 10000,
          "expected a bounded joltcad.clocks.v1 document")
    ids, groups = set(), defaultdict(list)
    for item in data["observations"]:
        ident = identifier(item["id"])
        check(ident not in ids, "duplicate trace ID")
        ids.add(ident)
        status = item["status"]
        check(status in ("ok", "failed", "abandoned", "timeout"), "invalid trace status")
        key = tuple(identifier(item[k]) for k in ("brief", "category", "route", "tool"))
        check(key[2] in HELPERS, "unknown trace route")
        timestamps = item["timestamps_ns"]
        check(isinstance(timestamps, dict) and set(timestamps) <= {k for pair in ENDPOINTS.values() for k in pair},
              "unknown clock endpoints")
        for timestamp in timestamps.values():
            check(type(timestamp) is int and 0 <= timestamp < 2**63, "expected monotonic integer nanoseconds")
        check(key[2] != "model" or "finished_image" not in timestamps,
              "model-only trace cannot supply a finished image")
        durations = {}
        for clock, (start, end) in ENDPOINTS.items():
            durations[clock] = None
            if end in timestamps:
                check(start in timestamps and timestamps[end] >= timestamps[start], f"unordered {clock}")
                durations[clock] = (timestamps[end]-timestamps[start])/1e6
        check(status != "ok" or any(t is not None for t in durations.values()), "success needs a clock endpoint")
        check(isinstance(item["remote_ns"], list) and len(item["remote_ns"]) <= 4096, "bad remote list")
        helpers = item["helpers"]
        check(isinstance(helpers, list) and len(helpers) <= 64 and
              all(isinstance(h, str) and 0 < len(h) <= 500 for h in helpers), "invalid helper disclosure")
        check(key[2] != "helper" or helpers, "helper route needs an explicit helper disclosure")
        repaired_native = key[2] in ("native", "model") and (bool(helpers) or bool(item.get("manual_fixes")))
        if repaired_native:
            status = "failed"
        row = dict(id=ident, status=status, clocks_ms=durations, helpers=helpers,
                   remote_calls=len(item["remote_ns"]), remote_ms=sum(counter(n, "remote") for n in item["remote_ns"])/1e6,
                   queue_ms=counter(item["queue_ns"], "queue")/1e6,
                   cache_hits=counter(item["cache_hits"], "cache hits"))
        if status != "ok":
            row["error"] = ("external fix on a native claim" if repaired_native
                            else identifier(item.get("failure_code", "unspecified")))
        for field in ("tokens", "edits", "manual_fixes", "retries", "binary_bytes", "download_bytes",
                      "peak_ram_bytes", "peak_vram_bytes", "disk_write_bytes", "allocations", "allocated_bytes"):
            row[field] = counter(item[field], field) if item.get(field) is not None else None
        groups[key].append(row)
    result = []
    for (brief, category, route, tool), rows in groups.items():
        task = summary(rows)
        task.update(brief=brief, category=category, route=route, tool=tool,
                    helpers=sorted({h for r in rows for h in r["helpers"]}),
                    resources={field: distribution(r[field] for r in rows)
                               for field in ("binary_bytes", "download_bytes", "peak_ram_bytes", "peak_vram_bytes",
                                             "disk_write_bytes", "allocations", "allocated_bytes")})
        tokens = [r["tokens"] for r in rows]
        task["missing_token_counts"] = tokens.count(None)
        task["tokens_per_accepted_asset"] = (sum(tokens)/task["successes"]
                                              if None not in tokens and task["successes"] else None)
        result.append(task)
    return dict(scope="Externally observed endpoints, without inferred prompt timings or tool rankings.",
                tasks=result)


def phases(path):
    """Aggregate the engine's opt-in v1 timing events without correlating unrelated requests."""
    groups, viewers = defaultdict(list), []
    lines = read(path).splitlines()
    check(0 < len(lines) <= 100000, "empty or excessive timing log")
    for line in lines:
        row = decode(line)
        check(row["v"] == 1, "unsupported timing log version")
        if row["event"] == "viewer":
            viewers.append(row)
            continue
        check(row["event"] == "request" and row["cache"] in ("warm", "cold", "none")
              and type(row["preview_hit"]) is bool and row["outcome"] in
              ("committed", "trial", "ok", "replayed", "cancelled", "deadline", "error"), "invalid request event")
        number(row["elapsed_us"], "elapsed_us")
        check(isinstance(row["phases_us"], dict) and len(row["phases_us"]) <= 128, "invalid phase map")
        for name, micros in row["phases_us"].items():
            identifier(name)
            number(micros, "phase duration")
        client = row.get("client_ms") or {}
        check(isinstance(client, dict) and set(client) <=
              {"generation", "queue", "transport", "return", "user_to_send"}, "invalid client metrics")
        row["client_ms"] = client
        groups[row["outcome"], row["cache"], row["preview_hit"]].append(row)
    summaries = []
    for (outcome, cache, hit), requests in groups.items():
        record = dict(outcome=outcome, cache=cache, preview_hit=hit, requests=len(requests),
                      elapsed_us=distribution(r["elapsed_us"] for r in requests))
        for field in ("phases_us", "client_ms"):
            names = sorted({k for r in requests for k in r[field]})
            record[field] = {k: distribution(r[field].get(k) for r in requests) for k in names}
        summaries.append(record)
    return dict(scope="Per-request and viewer events. No inferred endpoint timings or cross-event joins.",
                requests=summaries, viewer_events=len(viewers),
                viewer={k: distribution(r.get(k) for r in viewers)
                        for k in ("reload_to_frame_us", "write_to_frame_us")})


def validate_run(data):
    plan, observations = data["plan"], data["observations"]
    check(plan["schema"] == PROTOCOL["schema"] and plan["protocol_sha256"] == sha(canonical(PROTOCOL)),
          "incompatible protocol")
    check(all(type(plan[k]) is int for k in ("trials", "warm", "timeout_seconds"))
          and all(type(plan[k]) is bool for k in ("review", "require_labels"))
          and 1 <= plan["trials"] <= LIMIT["max_trials"] and 0 <= plan["warm"] <= 100 and
          0 < plan["timeout_seconds"] <= LIMIT["stage_seconds"], "invalid trial limits")
    width, height = plan["size"]
    check(type(width) is int and 128 <= width <= LIMIT["max_resolution"] and height == width*4//5,
          "invalid image dimensions")
    check(set(plan["engines"]) in ({"joltcad"}, set(TOOLS)) and set(plan["cases"]) <= set(BUILDERS)
          and plan["cases"] and set(plan["routes"]) <= set(HELPERS) and plan["routes"]
          and len(set(plan["routes"])) == len(plan["routes"]), "incomplete plan or unknown task")
    check(plan["helpers"] == HELPERS and plan["retries"] == LIMIT["retries"] and
          plan["model"] == "none (scripted replay)", "run controls changed")
    sheets = {name: fixture(name, width) for name in plan["cases"]}
    for name, meta in plan["cases"].items():
        expected = sheets[name]
        design, changes = jolt(expected)
        check(meta["reference_sha256"] == sha(canonical(expected))
              and meta["jolt_sha256"] == sha(design.encode()) and meta["edit_sha256"] == sha(changes.encode())
              and (meta["split"], meta["category"], meta["motion"]) ==
              (expected["split"], expected["category"], bool(expected["rig"])),
              "brief, category or reference changed after registration")
    remaining = {(name, route, trial, tool) for name in plan["cases"] for route in plan["routes"]
                 for trial in range(1, plan["trials"]+1) for tool in plan["engines"]}
    check(len(observations) == len(remaining) <= 512, "missing or additional observations")
    exports = {}
    for row in observations:
        name, route, trial, tool = key = tuple(row[k] for k in ("brief", "route", "trial", "tool"))
        check(key in remaining, "duplicate or unexpected observation")
        remaining.remove(key)
        check(row["status"] in ("ok", "timeout", "failed"), "unknown run status")
        order = list(plan["engines"])
        if (trial+list(plan["cases"]).index(name)+plan["routes"].index(route))%2 == 0:
            order.reverse()
        check(row["order"] == order.index(tool)+1, "paired run order changed")
        check(set(row["clocks_ms"]) == set(CLOCKS) and row["clocks_ms"]["prompt_to_preview"] is None,
              "scripted replay cannot certify prompt latency")
        for value in row["clocks_ms"].values():
            if value is not None:
                number(value, "clock")
        for value in row["resources"].values():
            if value is not None:
                number(value, "resource counter")
        if row["status"] != "ok":
            continue
        check(row["helpers"] == HELPERS[route] and row["retries"] == LIMIT["retries"]
              and row["manual_fixes"] == 0 and row["remote_calls"] == 0, "helper, retry or remote policy violated")
        for field in ("generator_to_model", "edit_to_accepted"):
            number(row["clocks_ms"][field], field, plan["timeout_seconds"]*1000)
        image = row["clocks_ms"]["generator_to_image"]
        check((image is None and route == "model") or
              (route != "model" and image is not None and
               row["clocks_ms"]["generator_to_model"] <= image <= plan["timeout_seconds"]*2000),
              "invalid finish clock")
        q = row["quality"]
        fingerprints = q["original"]["sha256"], q["revised"]["sha256"]
        check(fingerprints[0] != fingerprints[1], "unchanged export after a required edit")
        check(exports.setdefault((name, tool), fingerprints) == fingerprints,
              "inconsistent original or revised GLB hashes across passing trials")
        edits, parts = sheets[name]["edit"], sheets[name]["parts"]
        check(row["edits"] == sum(len(r) for r in edits.values()) and
              q["revision"]["changed"] == sorted(edits) and q["revision"]["protected"] == len(parts)-len(edits),
              "different revision or protected part count")
        check(q["revision"]["passed"] is True and not any(q["revision"][k] for k in
              ("lost_references", "unintended_changes", "missing_edits", "topology", "uv", "material",
               "weights", "changed_rig")), "invalid protected edit")
        check(q["original"]["rig"] == q["revised"]["rig"] and
              q["original"]["triangles"] == q["revised"]["triangles"], "changed rig or topology")
        for state in ("original", "revised"):
            asset = q[state]
            check(asset["meshes"] == len(parts) and 0 < asset["triangles"] <= LIMIT["triangles"]
                  and 0 < asset["bytes"] <= LIMIT["glb_bytes"]
                  and bool(asset["rig"]) == plan["cases"][name]["motion"]
                  and (not plan["require_labels"] or asset["material_labels"] is True),
                  "missing rig, asset, material names or excessive geometry")
            if "blender" in plan["engines"]:
                check(q["import"] and state in q["import"], "independent import result missing")
                imported = q["import"][state]
                check(all(imported[k] == asset[k] for k in ("meshes", "triangles")), "broken import")
                if asset["rig"]:
                    check(imported["poses"] >= 5 and imported["excursion_m"] > .15 and
                          0 <= imported["max_pose_error_m"] <= GATES["bound_tolerance_m"] and
                          0 <= imported["loop_seam_m"] <= GATES["loop_tolerance_m"], "failed rig or loop")
        check(len(row["resident"]) == (plan["warm"] if trial == 1 else 0), "missing resident samples")
        for sample in row["resident"]:
            for field in WARM:
                if tool != "blender" or field not in ("allocations", "allocated_bytes"):
                    number(sample[field], field)
        required_steps = {"create", "reopen", "edit"}
        if tool == "joltcad":
            required_steps.update(("export", "reexport"))
        if route != "model":
            required_steps.add("finish")
        if "blender" in plan["engines"]:
            required_steps.add("plates" if plan["review"] and route != "model" and trial == 1 else "verify")
        if plan["warm"] and trial == 1:
            required_steps.add("resident")
        check(set(row["processes"]) == required_steps and all(s["exit_code"] == 0 and not s["timeout"] and
              (s["peak_ram_bytes"] is None or s["peak_ram_bytes"] <= LIMIT["peak_rss_bytes"])
              and 0 <= s["milliseconds"] <= plan["timeout_seconds"]*1000 for s in row["processes"].values()),
              "unsuccessful or over-budget process labeled as passing")
        stages, clocks, counters = row["processes"], row["clocks_ms"], row["resources"]
        def elapsed(*names):
            return sum(stages[k]["milliseconds"] for k in names if k in stages)
        check(clocks["generator_to_model"] >= elapsed("create", "export")
              and clocks["edit_to_accepted"] >= elapsed("edit", "reexport")
              and (image is None or image >= clocks["generator_to_model"]+elapsed("finish")),
              "clock shorter than its measured stages")
        work = [s for k, s in stages.items() if k not in ("verify", "plates", "resident")]
        peaks = [s["peak_ram_bytes"] for s in work if s["peak_ram_bytes"] is not None]
        writes = [s["disk_write_bytes"] for s in work]
        check(counters["reopen_ram_bytes"] == stages["reopen"]["peak_ram_bytes"]
              and counters["peak_ram_bytes"] == max(peaks, default=None)
              and counters["disk_write_bytes"] == (None if None in writes else sum(writes))
              and counters["output_bytes"] >= q["original"]["bytes"]+q["revised"]["bytes"],
              "resource report differs from measured processes or artifacts")
    return plan


def summarize(data):
    plan = validate_run(data)
    groups, categories, pairs = defaultdict(list), defaultdict(list), defaultdict(dict)
    for row in data["observations"]:
        key = row["brief"], row["route"], row["tool"]
        groups[key].append(row)
        pairs[key[:2]][(row["trial"], row["tool"])] = row
    tasks = []
    for (brief, route, tool), rows in groups.items():
        meta = plan["cases"][brief]
        task = summary(rows)
        good = [r for r in rows if r["status"] == "ok"]
        task.update(brief=brief, category=meta["category"], split=meta["split"], route=route, tool=tool,
                    helpers=HELPERS[route], engineering_pass=len(good) == len(rows),
                    import_verified=len(good) == len(rows) and all(r["quality"]["import"] for r in good),
                    material_labels=len(good) == len(rows) and all(r["quality"][state]["material_labels"]
                        for r in good for state in ("original", "revised")),
                    resources={k: distribution(r["resources"].get(k) for r in rows) for k in RESOURCES},
                    cold_reopen_ms=distribution(r["processes"]["reopen"]["milliseconds"] for r in good),
                    resident={k: distribution(s[k] for r in good for s in r["resident"]) for k in WARM})
        task["delivery"] = {field: distribution(r["quality"]["original"][field] for r in good)
                            for field in ("meshes", "triangles", "bytes")}
        checked = [(r["trial"], r["quality"]["revision"]) for r in rows if "revision" in r["quality"]]
        task["revision"] = dict(requests=sum(r["edits"] for r in rows), checked=len(checked),
                                unchecked=len(rows)-len(checked),
                                passed=sum(v["passed"] is True for _, v in checked),
                                violations=[dict(trial=i, **v) for i, v in checked if v["passed"] is not True],
                                protected_parts_per_trial=good[0]["quality"]["revision"]["protected"] if good else None,
                                changed_parts_per_trial=good[0]["quality"]["revision"]["changed"] if good else [],
                                manual_fixes=sum(r["manual_fixes"] for r in rows))
        tasks.append(task)
        categories[(meta["category"], meta["split"], route, tool)].append(task)
    category_summary = []
    for (category, split, route, tool), entries in categories.items():
        values = [int(e["engineering_pass"]) for e in entries]
        category_summary.append(dict(category=category, split=split, route=route, tool=tool,
                                     briefs=len(values), complete_briefs=sum(values), pass_rate=mean(values),
                                     complete_briefs_wilson95=wilson(sum(values), len(values)),
                                     failures=[e["brief"] for e in entries if not e["engineering_pass"]]))
    differences = []
    if len(plan["engines"]) == 2:
        for (brief, route), runs in pairs.items():
            good = [(runs[i, "joltcad"], runs[i, "blender"]) for i in range(1, plan["trials"]+1)
                    if all(runs[i, t]["status"] == "ok" for t in TOOLS)]
            differences.append(dict(brief=brief, route=route, complete_pairs=len(good),
                                    incomplete_pairs=plan["trials"]-len(good),
                                    joltcad_minus_blender_ms={k: distribution(
                                        (a["clocks_ms"][k]-b["clocks_ms"][k]
                                        for a, b in good if all(x["clocks_ms"][k] is not None for x in (a,b))), signed=True)
                                        for k in CLOCKS}))
    return dict(scope=PROTOCOL["scope"], target=PROTOCOL["target"], engines=plan["engines"],
                host=plan["host"], protocol=PROTOCOL["schema"], tasks=tasks, categories=category_summary,
                paired=differences, engineering_pass=all(t["engineering_pass"] for t in tasks),
                visual_quality="unrated", lead=None,
                limits=["Pilot recipes are compact analogues. The original three designs remain development only.",
                        "Cold wall clocks include process startup, save and shutdown. File caches are not flushed.",
                        "Resident blocks exclude process startup. Native renderers and mesh topology can differ.",
                        "Absent counters are unknown. Repeated trials are not independent design briefs.",
                        "GLB material labels are reported separately. Overlapping starter UVs are allowed.",
                        "No Studio, collision, manufacture, artistic-quality or prompt-speed certification."])


class Budget:
    """The same predeclared relative margins apply to local and external counters."""
    def __init__(self, require_all):
        self.require_all = require_all
        self.failures, self.comparisons, self.missing = [], [], []

    def compare(self, label, new, old, margin=GATES["other_growth"]):
        if old is None or new is None:
            self.missing.append(label)
            if (old is not None and new is None) or self.require_all:
                self.failures.append(label+" lacks coverage")
            return
        number(old, label)
        number(new, label)
        ok = new <= old*(1+margin)
        self.comparisons.append(dict(metric=label, baseline=old, candidate=new, margin=margin, passed=ok))
        if not ok:
            self.failures.append(label+" exceeds budget")

    def report(self, scope, **details):
        return dict(passed=not self.failures, failures=self.failures, missing=self.missing,
                    comparisons=self.comparisons, **details, scope=scope, lead=None)


def trace_gate(current, baseline, require_all):
    """Only compare externally observed endpoints under an explicit, paired client protocol."""
    reports = [traces(data) for data in (current, baseline)]
    controls = current["controls"]
    check(controls == baseline["controls"] and controls["phase"] in ("cold", "warm"),
          "matched host, model, workload, phase and budgets required")
    for k in ("host", "model", "workload"):
        identifier(controls[k])
    check(len(controls["size"]) == 2 and all(type(n) is int and 1 <= n <= 16384 for n in controls["size"]),
          "invalid trace resolution")
    for k in ("time_limit_ms", "peak_ram_limit_bytes", "retry_limit"):
        check(type(controls[k]) is int and (k == "retry_limit" or controls[k] > 0), "invalid trace budget")
        number(controls[k], k)
    def pairs(data):
        return {r["id"]: (r["brief"], r["category"], r["route"], r["tool"], r["helpers"])
                for r in data["observations"]}
    check(pairs(current) == pairs(baseline), "unmatched attempts, routes or helper disclosures")
    budget = Budget(require_all)
    for data in (current, baseline):
        for r in data["observations"]:
            check(type(r["retries"]) is int and type(r["manual_fixes"]) is int,
                  "gate requires measured retry and manual-fix counts")
            if r["retries"] > controls["retry_limit"]:
                budget.failures.append(r["id"]+" exceeds retry budget")
    def name(row):
        return "/".join(row[k] for k in ("category", "brief", "route", "tool"))
    minimum = GATES["p95_min_successes"] if controls["phase"] == "warm" else GATES["min_paired_trials"]
    prior = {name(t): t for t in reports[1]["tasks"]}
    for task in reports[0]["tasks"]:
        prefix = name(task)
        old = prior[prefix]
        if task["failed"] or old["failed"]:
            budget.failures.append(prefix+" includes failed attempts")
        if task["successes"] < minimum or old["successes"] < minimum:
            budget.failures.append(prefix+" too few matched attempts")
        for family in ("clocks_ms", "resources"):
            for metric, stats in task[family].items():
                if metric == "generator_to_image" and task["route"] == "model":
                    continue
                before = old[family][metric]
                label = prefix+"/"+metric
                if any(0 < s["n"] < t["successes"] for s, t in ((stats, task), (before, old))):
                    budget.failures.append(label+" partial samples")
                limit = (controls["time_limit_ms"] if family == "clocks_ms"
                         else controls["peak_ram_limit_bytes"] if metric == "peak_ram_bytes" else None)
                if limit and any(s["n"] and s["max"] > limit for s in (stats, before)):
                    budget.failures.append(label+" exceeds absolute budget")
                margin = GATES["binary_growth"] if metric == "binary_bytes" else GATES["other_growth"]
                for point in (("median", "p95") if family == "clocks_ms" else ("median", "max")):
                    budget.compare(label+"."+point, stats[point], before[point], margin)
        metric = "tokens_per_accepted_asset"
        if any(0 < t["missing_token_counts"] < t["successes"]+t["failed"] for t in (task, old)):
            budget.failures.append(prefix+"/"+metric+" partial samples")
        budget.compare(prefix+"/"+metric, task[metric], old[metric])
    return budget.report("Paired external client observations. No inferred engineering or visual pass.",
                         controls=controls)


def gate(current, baseline, require_all=False):
    """Compare matched tasks only. Never let success on another task offset a failed check."""
    if "schema" in current or "schema" in baseline:
        return trace_gate(current, baseline, require_all)
    report, base_report = summarize(current), summarize(baseline)
    a, b = current["plan"], baseline["plan"]
    keys = ("schema", "protocol_sha256", "host", "model", "size", "cases", "routes", "trials", "warm",
            "require_labels", "review", "timeout_seconds", "helpers", "harness", "retries")
    check(all(a[k] == b[k] for k in keys) and list(a["cases"]) == list(b["cases"])
          and list(a["engines"]) == list(b["engines"]), "baseline host, controls, pairs or harness differ")
    budget = Budget(require_all)
    defects, compare = budget.failures, budget.compare
    if not report["engineering_pass"] or not base_report["engineering_pass"]:
        defects.append("at least one failed task or incomplete pair")
    if a["trials"] < GATES["min_paired_trials"]:
        defects.append("too few cold repetitions for a regression gate")
    if a["warm"] and a["warm"] < GATES["p95_min_successes"]:
        defects.append("resident p95 needs more warm repetitions")
    for tool in a["engines"]:
        for field in ("binary_bytes", "download_bytes"):
            compare(tool+"/"+field, a["engines"][tool][field], b["engines"][tool][field],
                    GATES["binary_growth"] if field == "binary_bytes" else GATES["other_growth"])
    def name(task):
        return "/".join(task[k] for k in ("brief", "route", "tool"))
    quality_changes = []
    old_tasks = {name(t): t for t in base_report["tasks"]}
    for new in report["tasks"]:
        prefix = name(new)
        old = old_tasks[prefix]
        for field in ("import_verified", "material_labels", "delivery"):
            if old[field] != new[field]:
                quality_changes.append(dict(task=prefix, field=field, baseline=old[field], candidate=new[field]))
        for field in ("import_verified", "material_labels"):
            if old[field] and not new[field]:
                defects.append(prefix+" lost "+field)
        for point in ("median", "p95"):
            compare(prefix+"/cold_reopen_ms."+point, new["cold_reopen_ms"][point], old["cold_reopen_ms"][point])
        for family in ("clocks_ms", "resident", "resources"):
            for metric, stats in new[family].items():
                if family == "clocks_ms" and (metric == "prompt_to_preview" or
                        metric == "generator_to_image" and new["route"] == "model"):
                    continue
                if stats["n"] < old[family][metric]["n"]:
                    defects.append(prefix+"/"+metric+" lost samples")
                if family == "resources" and any(0 < t[family][metric]["n"] < a["trials"] for t in (new, old)):
                    defects.append(prefix+"/"+metric+" partial samples")
                for point in ("median", "p95") if family != "resources" else ("median", "max"):
                    compare(prefix+"/"+metric+"."+point, stats[point], old[family][metric][point])
    return budget.report("Same-host measured regression gates. Missing metrics remain unverified.",
                         quality_and_delivery_changes=quality_changes)
