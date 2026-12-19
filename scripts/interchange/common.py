"""Shared input limits, portable paths, staging and detached engine calls."""

from __future__ import annotations

from contextlib import contextmanager
import hashlib
import json
import math
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import stat
import subprocess
import tempfile
import unicodedata

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
MIB = 1024 * 1024
FILE_MAX = 128 * MIB
JSON_MAX = 16 * MIB
RECIPE_MAX = 4 * MIB
TOTAL_MAX = 1024 * MIB
ITEM_MAX = 8192
ID = re.compile(r"[a-zA-Z0-9_.-]{1,64}")
HEX = re.compile(r"[0-9a-f]{64}")
WINDOWS = {"CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"} | {
    name + digit for name in ("COM", "LPT") for digit in "123456789¹²³"
}


def require(condition, error):
    if not condition:
        raise ValueError(error)


def finite(value, maximum=1e12):
    require(
        type(value) in (float, int) and abs(value) <= maximum, "expected a finite number within range"
    )
    return value


def integer(value, low=0, high=FILE_MAX):
    require(type(value) is int and low <= value <= high, f"expected integer in {low}..{high}")
    return value


def vector(value, n=3, maximum=1e12):
    require(isinstance(value, (tuple, list)) and len(value) == n, f"expected {n} numbers")
    return tuple(finite(v, maximum) for v in value)


def number(v):
    return "0" if finite(v, 1e6) == 0 else f"{v:.9g}"


def xyz(p, sep=","):
    return sep.join(map(number, p))


def digest(data):
    return hashlib.sha256(data).hexdigest()


def encode(value, pretty=False):
    return json.dumps(
        value,
        allow_nan=False,
        sort_keys=True,
        ensure_ascii=False,
        indent=2 if pretty else None,
        separators=None if pretty else (",", ":"),
    ).encode()


def decode(data, maximum=JSON_MAX):
    require(len(data) <= maximum, "JSON exceeds size limit")

    def pairs(items):
        obj = dict(items)
        require(len(obj) == len(items), "duplicate JSON key")
        return obj

    def real(text):
        result = float(text)
        require(math.isfinite(result), "nonfinite JSON number")
        return result

    obj = json.loads(data.decode("utf8"), object_pairs_hook=pairs, parse_float=real, parse_constant=real)
    require(isinstance(obj, dict), "expected JSON object")
    return obj


def read(path, maximum=FILE_MAX):
    path = Path(path)
    info = path.lstat()
    require(
        stat.S_ISREG(info.st_mode), f"expected a regular file, found link or special file: {path.name}"
    )
    require(info.st_size <= maximum, f"{path.name} exceeds {maximum} bytes")
    with path.open("rb") as src:
        data = src.read(maximum + 1)
    require(len(data) <= maximum, f"{path.name} grew beyond input limit")
    return data


def portable(name):
    """Validate an untrusted package path on every OS, including Windows."""
    require(
        isinstance(name, str) and 1 <= len(name) <= 384 and unicodedata.normalize("NFC", name) == name,
        "expected a portable relative path in NFC",
    )
    parts = name.split("/")
    require(len(parts) <= 16, "path is too deep")
    for part in parts:
        require(
            0 < len(part.encode()) <= 200
            and part not in (".", "..")
            and not re.search(r'[\x00-\x1f\x7f<>:"\\|?*]', part)
            and part[-1] not in ". "
            and part.split(".")[0].rstrip().upper() not in WINDOWS,
            f"unsafe relative path {name!r}",
        )
    return name


def relative(root, name):
    path = Path(root)
    for part in PurePosixPath(portable(name)).parts:
        path /= part
        require(
            not path.is_symlink() and not getattr(path, "is_junction", lambda: False)(),
            f"link in asset path {name}",
        )
    return path


def unused(path):
    require(
        path.parent.is_dir() and path.name and not os.path.lexists(path),
        f"choose an unused destination with an existing parent: {path}",
    )


def write(path, data):
    if isinstance(data, str):
        data = data.encode()
    with path.open("xb") as out:
        out.write(data)


def write_json(path, value):
    write(path, encode(value, pretty=True) + b"\n")


@contextmanager
def directory(path):
    """Publish only a completed new folder. Never merge into a user folder."""
    path = Path(path).absolute()
    unused(path)
    with tempfile.TemporaryDirectory(prefix="jolt-stage-", dir=path.parent) as temp:
        stage = Path(temp) / "content"
        stage.mkdir()
        yield stage
        unused(path)
        stage.rename(path)


def publish(temporary, path):
    unused(path)
    try:
        os.link(temporary, path)
    except FileExistsError:
        raise
    except OSError:  # FAT and removable media may not implement hard links.
        with path.open("xb") as out:
            try:
                with temporary.open("rb") as src:
                    shutil.copyfileobj(src, out)
            except BaseException:
                out.close()
                path.unlink(missing_ok=True)
                raise


def executable(name, tool=None):
    if os.path.isabs(name) or Path(name).parent != Path(".") or str(name).startswith("."):
        result = Path(name).absolute()
    else:
        result = shutil.which(str(name))
    require(result and Path(result).is_file(), f"executable not found: {name}")
    path = Path(result).absolute()
    if tool:
        allowed = {
            "joltcad": {"joltcad", "joltcad.exe", "joltcad-cli.exe"},
            "node": {"node", "nodejs", "node.exe"},
            "blender": {"blender", "blender.exe"},
        }
        require(path.name.lower() in allowed[tool], f"expected trusted {tool} executable")
        with path.open("rb") as stream:
            magic = stream.read(4)
        require(
            magic.startswith(b"MZ")
            or magic
            in (
                b"\x7fELF",
                b"\xcf\xfa\xed\xfe",
                b"\xfe\xed\xfa\xcf",
                b"\xca\xfe\xba\xbe",
                b"\xca\xfe\xba\xbf",
            )
            or tool == "joltcad"
            and path == ROOT / "joltcad",
            f"expected {tool} binary, scripts are not accepted",
        )
    # Preserve launcher symlinks (in particular /snap/bin/blender).
    return str(Path(result).absolute())


def engine(explicit=None):
    if explicit or os.getenv("JOLTCAD_BIN"):
        return executable(explicit or os.environ["JOLTCAD_BIN"], "joltcad")
    for path in (
        ROOT / "joltcad-cli.exe",
        ROOT / "JoltCAD.app/Contents/MacOS/joltcad",
        ROOT / "target/release/joltcad",
        ROOT / "target/release/joltcad.exe",
        ROOT / "joltcad",
    ):
        if path.is_file():
            return str(path)
    return executable("joltcad", "joltcad")


def run(argv, cwd, timeout=180):
    """Trusted binary and fixed scripts only. Never use a shell or an asset's executable."""
    env = os.environ.copy()
    for key in (
        "NODE_OPTIONS",
        "NODE_PATH",
        "PYTHONPATH",
        "PYTHONHOME",
        "BLENDER_USER_SCRIPTS",
        "BLENDER_SYSTEM_SCRIPTS",
        "BLENDER_USER_CONFIG",
        "BLENDER_USER_EXTENSIONS",
    ):
        env.pop(key, None)
    env.update({"PYTHONNOUSERSITE": "1", "RAYON_NUM_THREADS": "4"})
    with tempfile.TemporaryFile() as log:
        try:
            proc = subprocess.run(
                [str(x) for x in argv],
                cwd=cwd,
                env=env,
                stdin=subprocess.DEVNULL,
                stdout=log,
                stderr=subprocess.STDOUT,
                timeout=timeout,
                check=False,
            )
        except subprocess.TimeoutExpired as exc:
            raise ValueError(f"{Path(argv[0]).name} timed out after {timeout} s") from exc
        size = log.tell()
        log.seek(max(0, size - MIB))
        output = log.read().decode("utf8", errors="replace").strip()
        require(
            not proc.returncode, f"{Path(argv[0]).name} failed ({proc.returncode}): {output[-3000:]}"
        )
        return output


def commands(data):
    text = data.decode("utf8") if isinstance(data, bytes) else data
    for line in text.split("\n"):
        for cmd in line.split("//", 1)[0].split(";"):
            if cmd.strip():
                yield cmd.strip().split()


# Only declared asset arguments are dependencies. An object, a layer name
# or a line of engraved text can itself end with .png.
FILE_FIELDS = {
    "mat": ((5,), "texture"),
    "maps": ((2, 3, 4), "map"),
    "pbr": ((2, 3, 4), "map"),
    "paintmap": ((2,), "texture"),
    "photoguide": ((4, 5), "reference"),
    "emission": ((4,), "texture"),
    "panel": ((4,), "effect"),
    "hologram": ((2,), "effect"),
    "particles": ((11,), "effect"),
    "asset": ((1,), "effect"),
    "texrepair": ((2, 3), "texture"),
    "heightnormal": ((2,), "map"),
    "microdisplace": ((2,), "map"),
}
NAMED_FIELDS = {
    "finish": {"brush", "polish", "coat_normal", "coat_map", "thickness_map"},
    "layer": {"paint"},
    "stroke": {"stencil"},
}


def assets(data):
    """Discover only replay dependencies from the native grammar."""
    refs = {}
    folded = {}
    for fields in commands(data):
        op = fields[0]
        indices, role = FILE_FIELDS.get(op, ((), "map"))
        if op == "stroke" and fields[3:4] == ["project"]:
            indices = (4,)
        filenames = [fields[i] for i in indices if i < len(fields)]
        if op in NAMED_FIELDS:
            for field in fields[2:]:
                key, sep, name = field.partition("=")
                if sep and key in NAMED_FIELDS[op]:
                    filenames.append(name)
        for name in filenames:
            if name.endswith(".png"):
                require(
                    re.fullmatch(r"[a-zA-Z0-9_-][a-zA-Z0-9_.-]{0,123}\.png", name),
                    f"expected sibling PNG filename: {name}",
                )
                portable(name)
                require(folded.setdefault(name.casefold(), name) == name, f"case collision: {name}")
                refs[name] = role
                require(len(refs) <= ITEM_MAX, "too many referenced images")
    return refs


def recipe(path, relinks=None):
    path = Path(path)
    require(path.suffix in (".jolt", ".forge"), "expected .jolt or .forge")
    source = read(path, RECIPE_MAX)
    deps = {}
    missing = []
    total = len(source)
    for name in assets(source):
        try:
            data = read((relinks or {}).get(name, relative(path.parent, name)), 64 * MIB)
        except FileNotFoundError:
            missing.append(name)
            continue
        total += len(data)
        require(total <= TOTAL_MAX, "project exceeds 1 GiB")
        deps[name] = data
    require(not missing, "missing project assets: " + ", ".join(missing))
    return source, deps


def build(stage, binary, source, deps, stem="Scene"):
    require(len(source) <= RECIPE_MAX, "recipe exceeds 4 MiB, split it into stream sections")
    for name in assets(source):
        require(name in deps, f"missing project asset {name}")
        write(relative(stage, name), deps[name])
    src, dst = stage / f"{stem}.jolt", stage / f"{stem}.forge"
    write(src, source)
    report = run([binary, "build", dst, src], stage)
    return dst, report


def query(binary, scene, requests):
    """Read-only, generated subcommands, bounded batches against the staged scene."""
    answers = []
    for start in range(0, len(requests), 32):
        group = requests[start : start + 32]
        for q in group:
            require(
                re.fullmatch(r"(?:inspect|sockets|links) [A-Za-z0-9_.-]{1,64}", q),
                "invalid engine inspection request",
            )
        try:
            rows = run([binary, "run", scene, ";".join(group)], scene.parent).splitlines()
        except ValueError as exc:
            if "query output exceeds" not in str(exc) or len(group) == 1:
                raise
            middle = len(group) // 2
            answers.extend(query(binary, scene, group[:middle]))
            answers.extend(query(binary, scene, group[middle:]))
            continue
        require(
            rows and rows[0].startswith("rev=") and len(rows) == len(group),
            "unexpected engine inspection response",
        )
        rows[0] = rows[0].split(" ", 1)[1]
        answers.extend(rows)
    return answers


def blender(exe, stage, *args):
    return run(
        [
            executable(exe, "blender"),
            "--background",
            "--factory-startup",
            "--disable-autoexec",
            "--offline-mode",
            "--threads",
            "4",
            "--python-exit-code",
            "1",
            "--python",
            HERE / "blender_io.py",
            "--",
            *args,
        ],
        stage,
        240,
    )
