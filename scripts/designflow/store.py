"""Append-only revision DAG in a local SQLite file, independent of .forge journals."""

from __future__ import annotations

from contextlib import contextmanager
from pathlib import Path
import os
import re
import shutil
import sqlite3
import tempfile
import zlib

from .values import SOURCE_LIMIT, Error, check_keys, digest, encoded, identifier, parse, require, unpack

APP_ID = 0x4A444647
MAX_REVISIONS = 4096
MAX_DB = 256 << 20
SNAPSHOT_STRIDE = 32
REF = re.compile("[0-9a-f]{24}")

DDL = f"""
PRAGMA application_id={APP_ID};
PRAGMA user_version=2;
CREATE TABLE revisions (
    id TEXT PRIMARY KEY, parent TEXT, origin TEXT, kind TEXT NOT NULL,
    depth INTEGER NOT NULL, full INTEGER NOT NULL, payload BLOB NOT NULL,
    summary BLOB NOT NULL, doc_hash TEXT NOT NULL);
CREATE TABLE branches (
    name TEXT PRIMARY KEY, head TEXT NOT NULL, back BLOB NOT NULL, forward BLOB NOT NULL);
CREATE TABLE checkpoints (
    name TEXT PRIMARY KEY, revision TEXT NOT NULL, approved INTEGER NOT NULL);
CREATE TABLE assets (name TEXT PRIMARY KEY, data BLOB NOT NULL);
CREATE TABLE drafts (
    token TEXT PRIMARY KEY, branch TEXT NOT NULL, parent TEXT NOT NULL,
    payload BLOB NOT NULL);
"""


def publish(path, data):
    """Create a complete NEW file. No overwrite gap between a check and publication."""
    path = Path(path).absolute()
    require(not os.path.lexists(path), f"output exists: {path.name}", "exists")
    require(path.parent.is_dir(), "output directory does not exist", "file")
    with tempfile.TemporaryDirectory(dir=path.parent, prefix=".design-") as tmp:
        stage = Path(tmp) / "new"
        with stage.open("xb") as handle:
            handle.write(data)
            handle.flush()
            os.fsync(handle.fileno())
        try:
            os.link(stage, path)
        except FileExistsError as exc:
            raise Error("exists", f"output exists: {path.name}") from exc
        except OSError:
            # FAT and some network mounts lack hard links. Exclusive creation still
            # never replaces a source. Remove a failed copy that we created.
            with path.open("xb") as dest:
                try:
                    with stage.open("rb") as src:
                        shutil.copyfileobj(src, dest)
                    dest.flush()
                    os.fsync(dest.fileno())
                except BaseException:
                    dest.close()
                    path.unlink(missing_ok=True)
                    raise


def summary(audit):
    return {k: audit[k] for k in ("source", "geometry", "materials", "triangles")} | {
        "objects": len(audit["parts"])
    }


def diff(left, right):
    # Maps of *whole changed entries*, so an empty override or removed property
    # replays exactly. Immutable resources occur only in the periodic keyframes.
    return {
        key: {k: v for k, v in right.get(key, {}).items() if left.get(key, {}).get(k) != v}
        for key in ("params", "features")
    }


def apply_delta(previous, patch):
    check_keys(patch, "params features", "params features", "revision delta")
    result = previous.copy()
    for key, rows in patch.items():
        require(
            isinstance(rows, dict) and rows.keys() <= previous.get(key, {}).keys(),
            "invalid revision membership",
            "history",
        )
        if rows:
            result[key] = {**previous[key], **rows}
    return result


def revision_id(parent, origin, kind, doc_hash, stats):
    return digest([parent, origin, kind, doc_hash, stats])[:24]


def packed(data):
    return zlib.compress(encoded(data), 6)


def unpacked(blob, limit=SOURCE_LIMIT):
    return parse(unpack(blob, limit), limit)


def ref_name(name):
    require(not REF.fullmatch(identifier(name)), "reserved revision-like name", "reference")
    return name


def three_way(base, current, other):
    ours = diff(base, current)
    theirs = diff(base, other)
    conflicts = []
    for key in ours:
        for name in sorted(ours[key].keys() & theirs[key].keys()):
            if ours[key][name] != theirs[key][name]:
                conflicts.append({"field": key, "id": name})
    require(
        not conflicts,
        "both variants changed the same entries",
        "conflict",
        conflicts=conflicts[:32],
        total=len(conflicts),
    )
    return apply_delta(current, theirs)


class Store:
    """Readers use immutable revision IDs. Writers recheck the head under BEGIN IMMEDIATE."""

    def __init__(self, path, create=False):
        self.path = Path(path).absolute()
        if not create:
            require(
                self.path.suffix in (".db", ".jdesign")
                and self.path.is_file()
                and not self.path.is_symlink()
                and self.path.stat().st_size <= MAX_DB,
                "expected a regular local design file",
                "file",
            )
            with self.path.open("rb") as handle:
                require(handle.read(16) == b"SQLite format 3\x00", "invalid design database header", "format")
        for suffix in ("-wal", "-shm", "-journal"):
            require(not Path(str(self.path) + suffix).is_symlink(), "unsafe journal symlink", "file")
        self.conn = sqlite3.connect(
            self.path.as_uri() + ("?mode=rwc" if create else "?mode=rw"),
            uri=True,
            timeout=3,
            isolation_level=None,
        )
        try:
            conn = self.conn
            conn.row_factory = sqlite3.Row
            conn.setlimit(sqlite3.SQLITE_LIMIT_LENGTH, 10 << 20)
            conn.setlimit(sqlite3.SQLITE_LIMIT_ATTACHED, 0)
            conn.execute("PRAGMA trusted_schema=OFF")
            conn.execute("PRAGMA synchronous=FULL")
            if create:
                conn.executescript(DDL)
            require(
                conn.execute("PRAGMA application_id").fetchone()[0] == APP_ID
                and conn.execute("PRAGMA user_version").fetchone()[0] == 2,
                "unknown design database, use init with a supported JSON recipe",
                "format",
            )
            require(
                not conn.execute(
                    "SELECT 1 FROM sqlite_schema WHERE type IN ('trigger','view')"
                    " OR sql LIKE 'CREATE VIRTUAL%'"
                ).fetchone(),
                "unexpected database schema",
                "format",
            )
            page_size = conn.execute("PRAGMA page_size").fetchone()[0]
            conn.execute(f"PRAGMA max_page_count={MAX_DB // page_size}")
        except BaseException:
            self.close()
            raise

    def close(self):
        self.conn.close()

    @classmethod
    def create(cls, path, doc, audit, assets):
        path = Path(path).absolute()
        require(not os.path.lexists(path), f"output exists: {path.name}", "exists")
        require(
            not any(os.path.lexists(str(path) + suffix) for suffix in ("-journal", "-wal", "-shm")),
            "new design has a pre-existing database sidecar",
            "file",
        )
        with tempfile.TemporaryDirectory(dir=path.parent, prefix=".design-") as tmp:
            stage = Path(tmp) / "Graph.db"
            db = cls(stage, create=True)
            try:
                with db.transaction():
                    rev = db.insert(None, None, "init", None, doc, audit)
                    db._branch("main", rev)
                    db.conn.executemany("INSERT INTO assets VALUES (?,?)", sorted(assets.items()))
            finally:
                db.close()
            publish(path, stage.read_bytes())
        return rev

    @contextmanager
    def transaction(self):
        self.conn.execute("BEGIN IMMEDIATE")
        try:
            yield
            self.conn.execute("COMMIT")
        except BaseException:
            if self.conn.in_transaction:
                self.conn.execute("ROLLBACK")
            raise

    def head(self, branch, expected=None):
        row = self.conn.execute("SELECT * FROM branches WHERE name=?", (ref_name(branch),)).fetchone()
        require(row, f"unknown branch {branch}", "branch")
        if expected is not None:
            require(
                expected == row["head"],
                "branch head changed, inspect before retrying",
                "stale",
                branch=branch,
                expected=expected,
                actual=row["head"],
            )
        return row["head"]

    def resolve(self, ref):
        require(isinstance(ref, str), "expected a branch, checkpoint or full revision", "reference")
        if REF.fullmatch(ref):
            self.row(ref)
            return ref
        name = ref_name(ref)
        row = self.conn.execute(
            "SELECT head FROM branches WHERE name=? UNION ALL SELECT revision FROM checkpoints WHERE name=?",
            (name, name),
        ).fetchone()
        require(row, f"unknown reference {name}", "reference")
        return row[0]

    def root(self):
        row = self.conn.execute("SELECT id FROM revisions WHERE parent IS NULL").fetchone()
        require(row, "missing approval revision", "history")
        return row[0]

    def row(self, rev):
        row = self.conn.execute("SELECT * FROM revisions WHERE id=?", (rev,)).fetchone()
        require(row, f"unknown revision {rev}", "history")
        stats = parse(row["summary"])
        require(
            revision_id(row["parent"], row["origin"], row["kind"], row["doc_hash"], stats) == rev,
            "revision identity mismatch",
            "history",
        )
        return row

    def load(self, rev):
        pending = []
        for _ in range(SNAPSHOT_STRIDE):
            row = self.row(rev)
            pending.append(row)
            if row["full"]:
                break
            rev = row["parent"]
        else:
            raise Error("history", "missing bounded keyframe")
        doc = None
        for row in reversed(pending):
            payload = unpacked(row["payload"])
            doc = payload if doc is None else apply_delta(doc, payload)
            require(digest(doc) == row["doc_hash"], "revision digest mismatch", "history")
        return doc

    def asset(self, name):
        row = self.conn.execute("SELECT data FROM assets WHERE name=?", (identifier(name),)).fetchone()
        require(row, f"missing embedded image {name}", "reference")
        return row[0]

    def insert(self, parent, origin, kind, before, doc, audit):
        stats = summary(audit)
        fingerprint = digest(doc)
        rev = revision_id(parent, origin, kind, fingerprint, stats)
        if self.conn.execute("SELECT 1 FROM revisions WHERE id=?", (rev,)).fetchone():
            self.row(rev)
            return rev
        require(
            self.conn.execute("SELECT count(*) FROM revisions").fetchone()[0] < MAX_REVISIONS,
            "revision limit, export a fresh recipe to start another archive",
            "limit",
        )
        depth = self.row(parent)["depth"] + 1 if parent else 0
        full = int(depth % SNAPSHOT_STRIDE == 0)
        change = doc if full else diff(before, doc)
        if not full:
            require(digest(apply_delta(before, change)) == fingerprint, "immutable graph changed", "locked")
        self.conn.execute(
            "INSERT INTO revisions VALUES(?,?,?,?,?,?,?,?,?)",
            (rev, parent, origin, kind, depth, full, packed(change), encoded(stats), fingerprint),
        )
        return rev

    def _available(self, name):
        ref_name(name)
        require(
            not self.conn.execute(
                "SELECT 1 FROM branches WHERE name=? UNION ALL SELECT 1 FROM checkpoints WHERE name=?",
                (name, name),
            ).fetchone(),
            "branch or checkpoint name already taken",
            "exists",
        )

    def _branch(self, name, rev):
        self._available(name)
        require(
            self.conn.execute("SELECT count(*) FROM branches").fetchone()[0] < 128, "branch limit", "limit"
        )
        self.conn.execute("INSERT INTO branches VALUES(?,?,?,?)", (name, rev, encoded([]), encoded([])))

    def mark(self, branch, expected, target, name, kind, approved=False):
        with self.transaction():
            self.head(branch, expected)
            if kind == "branch":
                self._branch(name, target)
            else:
                self._available(name)
                require(type(approved) is bool, "approved must be a boolean")
                self.conn.execute("INSERT INTO checkpoints VALUES(?,?,?)", (name, target, int(approved)))

    def stack(self, branch, expected):
        self.head(branch, expected)
        row = self.conn.execute("SELECT back,forward FROM branches WHERE name=?", (branch,)).fetchone()
        return parse(row["back"]), parse(row["forward"])

    def travel_target(self, branch, expected, kind):
        back, forward = self.stack(branch, expected)
        stack = back if kind == "undo" else forward
        require(stack, f"nothing to {kind}", "history")
        return stack[-1]

    def commit(self, branch, expected, before, graph, audit, kind="edit", origin=None, new_branch=None):
        with self.transaction():
            self.head(branch, expected)
            if new_branch is not None:
                self._branch(new_branch, expected)
                branch = new_branch
            back, forward = self.stack(branch, expected)
            if kind in ("undo", "redo"):
                require(origin == self.travel_target(branch, expected, kind), "history changed", "stale")
                if kind == "undo":
                    back.pop()
                    forward.append(expected)
                else:
                    forward.pop()
                    back.append(expected)
            else:
                back.append(expected)
                forward = []
            rev = self.insert(expected, origin, kind, before.doc, graph.doc, audit)
            self.conn.execute(
                "UPDATE branches SET head=?,back=?,forward=? WHERE name=?",
                (rev, encoded(back), encoded(forward), branch),
            )
            return rev

    def keep_draft(self, branch, parent, before, graph, only, name):
        patch = diff(before.doc, graph.doc)
        record = {"delta": patch, "only": only, "source": digest(graph.source), "name": name}
        token = digest([branch, parent, record])[:32]
        with self.transaction():
            self.head(branch, parent)
            self.conn.execute(
                "INSERT OR IGNORE INTO drafts VALUES(?,?,?,?)", (token, branch, parent, packed(record))
            )
            self.conn.execute(
                "DELETE FROM drafts WHERE rowid NOT IN "
                "(SELECT rowid FROM drafts ORDER BY rowid DESC LIMIT 32)"
            )
        return token

    def draft(self, token, branch, parent):
        require(isinstance(token, str) and re.fullmatch("[0-9a-f]{32}", token), "invalid draft token")
        row = self.conn.execute("SELECT * FROM drafts WHERE token=?", (token,)).fetchone()
        require(row, "draft missing or evicted", "draft")
        require(row["branch"] == branch and row["parent"] == parent, "draft belongs to another head", "stale")
        record = unpacked(row["payload"], 2 * SOURCE_LIMIT)
        require(digest([branch, parent, record])[:32] == token, "draft digest mismatch", "draft")
        return record

    def history(self, rev, start, size):
        rows = []
        for index in range(MAX_REVISIONS):
            row = self.row(rev)
            if index >= start:
                if len(rows) == size:
                    return {"items": rows, "next": index}
                rows.append(
                    {
                        "rev": rev,
                        "parent": row["parent"],
                        "origin": row["origin"],
                        "kind": row["kind"],
                        **parse(row["summary"]),
                        "stored_bytes": len(row["payload"]),
                        "full": bool(row["full"]),
                    }
                )
            rev = row["parent"]
            if rev is None:
                return {"items": rows}
        raise Error("history", "revision history exceeds limit")

    def refs(self):
        return {
            "branches": {
                row["name"]: row["head"]
                for row in self.conn.execute("SELECT name,head FROM branches ORDER BY name")
            },
            "checkpoints": {
                row["name"]: {"rev": row["revision"], "approved": bool(row["approved"])}
                for row in self.conn.execute("SELECT * FROM checkpoints ORDER BY name")
            },
        }

    def common(self, a, b):
        parents = {
            r["id"]: (r["parent"], r["origin"] if r["kind"] == "merge" else None)
            for r in self.conn.execute("SELECT id,parent,origin,kind FROM revisions")
        }

        def ancestors(tip):
            stack, seen = [tip], set()
            while stack:
                key = stack.pop()
                if key and key not in seen:
                    require(key in parents and len(seen) < MAX_REVISIONS, "invalid revision DAG", "history")
                    stack.extend(parents[key])
                    seen.add(key)
            return seen

        shared = ancestors(a) & ancestors(b)
        # A criss-cross history can have several incomparable merge bases.
        # Refuse it instead of guessing an ancestor and losing an edit.
        bases = shared - {p for rev in shared for p in parents[rev] if p}
        require(len(bases) == 1, "ambiguous merge base", "conflict")
        return next(iter(bases))
