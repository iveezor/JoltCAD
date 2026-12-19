"""Bounded input and exclusive output shared by the offline comparison commands."""
import hashlib
import json
import math
import re
from pathlib import Path

HERE = Path(__file__).resolve().parent
MiB = 1024**2


def check(condition, message):
    if not condition:
        raise ValueError(message)


def number(value, label, upper=1e15):
    check(type(value) in (int, float) and 0 <= value <= upper and math.isfinite(value),
          f"invalid {label}")
    return value


def identifier(value):
    check(isinstance(value, str) and re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,63}", value),
          "expected a short identifier")
    return value


def read(path, maximum=16*MiB):
    check(path.is_file() and not path.is_symlink() and path.stat().st_size <= maximum,
          f"expected a regular file up to {maximum} bytes: {path}")
    with path.open("rb") as stream:
        raw = stream.read(maximum+1)
    check(len(raw) <= maximum, "file too large")
    return raw


def unique(pairs):
    result = dict(pairs)
    check(len(result) == len(pairs), "duplicate JSON field")
    return result


def decode(raw):
    def invalid(value):
        raise ValueError(f"invalid JSON number {value}")
    return json.loads(raw, object_pairs_hook=unique, parse_constant=invalid)


def load(path):
    return decode(read(path))


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False).encode()


def sha(data):
    return hashlib.sha256(data).hexdigest()


def save(path, value):
    data = json.dumps(value, indent=2, allow_nan=False)+"\n" if not isinstance(value, str) else value
    with path.open("x", encoding="utf-8", newline="\n") as out:
        out.write(data)


def fresh_dir(path):
    path.mkdir(mode=0o700, parents=True, exist_ok=False)
    return path.resolve()


PROTOCOL = load(HERE/"protocol.json")
LIMIT = PROTOCOL["budget"]
GATES = PROTOCOL["gates"]
TOOLS = ("joltcad", "blender")
