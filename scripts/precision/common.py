"""Input limits and explicit units shared by the precision commands."""
import json
import math
import re
from dataclasses import dataclass
from pathlib import Path

UNITS = {"mm": 1., "cm": 10., "m": 1000., "in": 25.4}
MAX_FACES = 1200
MAX_TRIANGLES = 250_000
MAX_INSTANCES = 64


class Rejected(ValueError):
    def __init__(self, message, **details):
        self.details = details
        super().__init__(message)


def require(test, message):
    if not test:
        raise Rejected(message)


def number(value, label="number", low=-1e9, high=1e9):
    require(type(value) in (int, float) and low <= value <= high,
            f"{label} must be a finite number in [{low:g}, {high:g}]")
    return float(value)


def boolean(value, label):
    require(type(value) is bool, f"{label} must be true or false")
    return value


def name(value):
    require(isinstance(value, str) and re.fullmatch(r"[A-Za-z][A-Za-z0-9_-]{0,47}", value),
            f"invalid ID {str(value)[:60]!r} (use a letter then letters, digits, _ or -)")
    return value


def array(value, label, minimum, maximum):
    require(isinstance(value, list) and minimum <= len(value) <= maximum,
            f"{label} needs {minimum} to {maximum} items")
    return value


def fields(value, allowed, required=""):
    require(isinstance(value, dict), "expected a JSON object")
    extra = value.keys() - set(allowed.split())
    missing = set(required.split()) - value.keys()
    require(not extra, f"unknown fields {', '.join(sorted(extra))[:180]}")
    require(not missing, f"missing fields {', '.join(sorted(missing))}")


def table(value, label, maximum):
    require(isinstance(value, dict) and len(value) <= maximum,
            f"{label} must be an object with at most {maximum} named entries")
    for key in value:
        name(key)
    return value


def direction(value):
    vec = [number(x, "axis") for x in array(value, "axis", 3, 3)]
    length = math.hypot(*vec)
    require(length > 1e-12, "axis must have nonzero length")
    return tuple(x / length for x in vec)


def load_json(source):
    def unique(pairs):
        out = {}
        for k, v in pairs:
            require(k not in out, f"duplicate key {k[:60]!r}")
            out[k] = v
        return out

    def reject(text):
        raise Rejected(f"non-finite number {text}")

    with Path(source).open("rb") as stream:
        data = stream.read(4_194_305)
    require(len(data) <= 4_194_304, "JSON exceeds 4 MiB")
    return json.loads(data, object_pairs_hook=unique, parse_constant=reject)


def dump(value):
    return json.dumps(value, allow_nan=False, indent=2, sort_keys=True) + "\n"


@dataclass(frozen=True)
class Units:
    unit: str
    tol: float  # mm throughout the kernel

    def __post_init__(self):
        require(self.unit in UNITS, "unit must be mm, cm, m or in")
        number(self.tol, "modeling tolerance in mm", 1e-7, 0.1)

    @property
    def factor(self):
        return UNITS[self.unit]

    def length(self, value):
        return number(number(value) * self.factor, "length in mm", -1e6, 1e6)

    def size(self, value):
        mm = self.length(value)
        require(mm > self.tol, f"dimension must exceed tolerance {self.tol:g} mm")
        return mm

    def xyz(self, value):
        return tuple(self.length(x) for x in array(value, "point", 3, 3))


def design(path, overrides=()):
    doc = load_json(path)
    fields(doc, "name unit tolerance parameters sketches parts assembly measurements", "name unit tolerance")
    name(doc["name"])
    unit = doc["unit"]
    require(unit in UNITS, "unit must be mm, cm, m or in")
    params = table(doc.get("parameters", {}), "parameters", 128)
    for key, value in params.items():
        number(value, key)
    for override in overrides:
        key, _, value = override.partition("=")
        require(key in params and value, f"expected a declared parameter NAME=value, got {override[:60]!r}")
        params[key] = number(float(value), key)

    def substitute(value, depth=0):
        require(depth <= 32, "design nested too deeply")
        if isinstance(value, list):
            return [substitute(v, depth + 1) for v in value]
        if isinstance(value, dict):
            return {k: substitute(v, depth + 1) for k, v in value.items()}
        if isinstance(value, str) and value.startswith("$"):
            require(value[1:] in params, f"unknown parameter {value[:60]!r}")
            return params[value[1:]]
        return value

    doc = substitute(doc)
    units = Units(unit, number(doc["tolerance"]) * UNITS[unit])
    return doc, units
