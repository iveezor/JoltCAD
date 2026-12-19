"""Closed expression language. Python's parser supplies syntax only."""

from __future__ import annotations

import ast
import hashlib
import json
import math
import re
import zlib
from dataclasses import dataclass
from functools import lru_cache

SOURCE_LIMIT = 1 << 20
REQUEST_LIMIT = 256 << 10
COMMAND_LIMIT = 4 << 20
FORMAT = "jolt.design/2"


class Error(ValueError):
    def __init__(self, code, reason, **detail):
        super().__init__(reason)
        self.detail = {"code": code, "reason": str(reason)[:500], **detail}

    def for_feature(self, name):
        self.detail.setdefault("feature", name)
        return self


def require(test, reason, code="schema", **detail):
    if not test:
        raise Error(code, reason, **detail)


def check_keys(obj, allowed, mandatory="", where="object"):
    require(isinstance(obj, dict), f"{where} must be an object")
    extra = obj.keys() - set(allowed.split())
    missing = set(mandatory.split()) - obj.keys()
    if extra or missing:
        raise Error("schema", f"check keys in {where}", unknown=sorted(extra)[:12], missing=sorted(missing))


def items(seq, low=0, high=256, where="list"):
    require(isinstance(seq, list) and low <= len(seq) <= high, f"{where} needs {low}..{high} entries")
    return seq


def count(n, lo=0, hi=65535, where="count"):
    require(type(n) is int and lo <= n <= hi, f"{where} needs an integer in {lo}..{hi}")
    return n


def string(s, limit=128):
    require(
        isinstance(s, str) and 0 < len(s) <= limit and s.isprintable(),
        f"expected 1..{limit} printable characters",
    )
    return s


def identifier(s):
    require(
        isinstance(s, str) and re.fullmatch("[A-Za-z][A-Za-z0-9_]{0,31}", s),
        "expected a stable ASCII ID (letter followed by up to 31 letters, digits or underscores)",
    )
    return s


def native_id(s):
    require(
        isinstance(s, str) and re.fullmatch("[A-Za-z][A-Za-z0-9_.-]{0,63}", s),
        "invalid native name, expected 1..64 letters, digits, dots, underscores or hyphens",
    )
    return s


def encoded(obj):
    return json.dumps(obj, ensure_ascii=False, sort_keys=True, separators=(",", ":"), allow_nan=False).encode(
        "utf-8"
    )


def digest(obj):
    return hashlib.sha256(obj if isinstance(obj, bytes) else encoded(obj)).hexdigest()


def unpack(data, limit):
    """Reject extra streams, truncation and unbounded database or PNG payloads."""
    d = zlib.decompressobj()
    try:
        raw = d.decompress(data, limit + 1)
    except zlib.error as exc:
        raise Error("data", "invalid compressed data") from exc
    require(len(raw) <= limit, "oversized compressed data", "limit")
    require(d.eof and not d.unused_data, "truncated data or trailing stream", "data")
    return raw


def parse(data, limit=SOURCE_LIMIT):
    require(len(data) <= limit, f"JSON exceeds {limit} bytes", "limit")

    def unique(pairs):
        obj = dict(pairs)
        require(len(obj) == len(pairs), "duplicate JSON key", "json")
        return obj

    def finite(n):
        v = float(n)
        require(math.isfinite(v), "invalid number", "json")
        return v

    try:
        doc = json.loads(
            data.decode("utf-8"), object_pairs_hook=unique, parse_constant=finite, parse_float=finite
        )
        pending = [(doc, 0)]
        while pending:
            value, depth = pending.pop()
            require(depth <= 32, "JSON nesting exceeds 32", "limit")
            if isinstance(value, (list, dict)):
                values = value.values() if isinstance(value, dict) else value
                pending.extend((v, depth + 1) for v in values)
            elif type(value) is int:
                require(abs(value) <= 2**53, "integer out of range", "limit")
        # Reject isolated UTF-16 surrogates even when escaped in the input.
        encoded(doc)
        return doc
    except Error:
        raise
    except (ValueError, RecursionError, OverflowError) as exc:
        raise Error("json", "invalid UTF-8 JSON") from exc


@dataclass(frozen=True)
class Qty:
    v: float
    unit: str = "scalar"

    def __post_init__(self):
        require(
            type(self.v) in (float, int) and abs(self.v) <= 1e12,
            "nonfinite or out of range quantity",
            "number",
        )

    def as_unit(self, unit):
        require(self.unit == unit, f"expected {unit}, found {self.unit}", "unit", expected=unit)
        return self.v


UNITS = {
    "mm": Qty(0.001, "length"),
    "cm": Qty(0.01, "length"),
    "m": Qty(1, "length"),
    "inch": Qty(0.0254, "length"),
    "ft": Qty(0.3048, "length"),
    "deg": Qty(1, "angle"),
    "rad": Qty(180 / math.pi, "angle"),
    "s": Qty(1, "time"),
    "ms": Qty(0.001, "time"),
}
TYPES = ("length", "angle", "time", "scalar", "count", "color", "bool")
SUFFIX = re.compile(r"(?<![\w.])((?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?)(mm|cm|m|inch|ft|deg|rad|ms|s)\b")


@lru_cache(maxsize=512)
def syntax(expr):
    require(len(expr) <= 256 and expr.isascii(), "expression must be 1..256 ASCII characters", "expression")
    try:
        tree = ast.parse(SUFFIX.sub(r"(\1*\2)", expr), mode="eval").body
    except (SyntaxError, ValueError, RecursionError) as exc:
        raise Error("expression", "invalid expression syntax") from exc
    require(sum(1 for _ in ast.walk(tree)) <= 96, "expression too complex", "limit")
    return tree


def evaluate(node, lookup):
    def visit(n):
        return evaluate(n, lookup)

    if isinstance(node, ast.Name):
        if node.id in UNITS:
            return UNITS[node.id]
        if node.id == "pi":
            return Qty(math.pi)
        return lookup(node.id)
    if isinstance(node, ast.Constant):
        return Qty(node.value)
    if isinstance(node, ast.UnaryOp) and isinstance(node.op, (ast.UAdd, ast.USub)):
        v = visit(node.operand)
        require(isinstance(v, Qty), "expected a number", "unit")
        return Qty(-v.v if isinstance(node.op, ast.USub) else v.v, v.unit)
    if isinstance(node, ast.BinOp):
        a, b = visit(node.left), visit(node.right)
        require(isinstance(a, Qty) and isinstance(b, Qty), "expected numeric operands", "unit")
        if isinstance(node.op, ast.Add):
            return Qty(a.v + b.as_unit(a.unit), a.unit)
        if isinstance(node.op, ast.Sub):
            return Qty(a.v - b.as_unit(a.unit), a.unit)
        if isinstance(node.op, ast.Mult):
            if a.unit == "scalar":
                return Qty(a.v * b.v, b.unit)
            return Qty(a.v * b.as_unit("scalar"), a.unit)
        if isinstance(node.op, ast.Div):
            require(b.v != 0, "division by zero", "expression")
            if a.unit == b.unit:
                return Qty(a.v / b.v)
            return Qty(a.v / b.as_unit("scalar"), a.unit)
    if isinstance(node, ast.Call) and isinstance(node.func, ast.Name) and not node.keywords:
        name = node.func.id
        args = [visit(arg) for arg in node.args]
        require(args and all(isinstance(q, Qty) for q in args), "expected numeric arguments", "unit")
        first = args[0]
        if name in ("min", "max") and len(args) >= 2:
            values = [q.as_unit(first.unit) for q in args]
            return Qty((min if name == "min" else max)(values), first.unit)
        if name == "mix" and len(args) == 3:
            return Qty(
                first.v + (args[1].as_unit(first.unit) - first.v) * args[2].as_unit("scalar"), first.unit
            )
        if len(args) == 1:
            if name in ("cos", "sin"):
                return Qty((math.cos if name == "cos" else math.sin)(math.radians(first.as_unit("angle"))))
            if name == "abs":
                return Qty(abs(first.v), first.unit)
            if name in ("floor", "ceil", "round"):
                fn = {"floor": math.floor, "ceil": math.ceil, "round": round}[name]
                return Qty(fn(first.as_unit("scalar")))
    raise Error("expression", "only names, units, numeric + - * / and documented functions are allowed")


class Values:
    """Bare JSON numbers use the declared drafting unit. Expressions are dimensional."""

    def __init__(self, unit, lookup):
        require(unit in ("mm", "cm", "m", "inch", "ft"), "unknown drafting unit", "unit")
        self.unit, self.lookup = unit, lookup

    def read(self, raw, kind):
        if isinstance(raw, str) and raw.startswith("="):
            raw = evaluate(syntax(raw[1:].strip()), self.lookup)
        if kind == "color":
            require(isinstance(raw, str) and re.fullmatch("[0-9a-fA-F]{6}", raw), "expected RRGGBB", "color")
            return raw.upper()
        if kind == "bool":
            require(type(raw) is bool, "expected a boolean", "unit")
            return raw
        if kind in ("path", "field"):
            return items(raw, 2, 512, kind)
        if isinstance(raw, str):
            stripped = raw[1:] if raw[:1] in "+-" else raw
            require(SUFFIX.fullmatch(stripped), "use number + unit or =formula", "unit")
            raw = evaluate(syntax(raw), self.lookup)
        if isinstance(raw, Qty):
            val = raw.as_unit("scalar" if kind == "count" else kind)
        else:
            require(type(raw) in (int, float), f"expected a {kind}", "unit", expected=kind)
            val = raw * (UNITS[self.unit].v if kind == "length" else 1)
        if kind == "count":
            require(val == int(val), "count must be integral", "unit")
            count(int(val), 0, 2_000_000)
            val, kind = int(val), "scalar"
        return Qty(val, kind)

    def number(self, raw, kind="scalar"):
        return self.read(raw, kind).v

    def length(self, value):
        return self.number(value, "length")

    def vector(self, raw, n=3, kind="length"):
        return tuple(self.number(v, kind) for v in items(raw, n, n, "vector"))

    def integer(self, raw, low, high):
        return count(self.number(raw, "count"), low, high)


def parameters(doc):
    definitions = doc.get("params", {})
    require(isinstance(definitions, dict) and len(definitions) <= 256, "expected up to 256 parameters")
    result, dependencies, active = {}, {}, []

    def visit(name):
        if active:
            dependencies[active[-1]].add(name)
        if name in result:
            return result[name]
        require(name in definitions, f"unknown parameter {name}", "reference")
        require(
            name not in active and len(active) < 48,
            "parameter cycle or depth limit",
            "cycle",
            path=active + [name],
        )
        d = definitions[name]
        check_keys(d, "type value min max label", "type value", f"parameter {name}")
        kind = d["type"]
        require(kind in TYPES, f"unknown type for {name}")
        if "label" in d:
            string(d["label"])
        dependencies[name] = set()
        active.append(name)
        try:
            value = values.read(d["value"], kind)
            for key, cmp in (("min", lambda a, b: a >= b), ("max", lambda a, b: a <= b)):
                if key in d:
                    require(isinstance(value, Qty), "bounds require a number", "unit")
                    require(
                        cmp(value.v, values.read(d[key], kind).v),
                        f"{name} violates {key}",
                        "range",
                        parameter=name,
                        limit=d[key],
                    )
            result[name] = value
            return value
        except Error as exc:
            exc.detail.setdefault("parameter", name)
            raise
        finally:
            active.pop()

    values = Values(doc.get("units", "m"), visit)
    for name in definitions:
        identifier(name)
        require(name not in UNITS and name != "pi", f"reserved parameter {name}")
        visit(name)
    return result, dependencies


def plain(v):
    return [v.v, v.unit] if isinstance(v, Qty) else v
