"""Exercise real database commands against disposable workspace upgrades."""
from binascii import crc32
import fcntl
import os
from pathlib import Path
from random import Random
import runpy
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, os.environ["KERN_TREE"])
from schema_cases import OPTIONAL, VALUES, changes, future_files, optional, renamed, retyped, swapped, typed_tables
from forms.log import Delete, Put, record
from forms.storage import decode, encode
from forms.table import Table

HERE = Path(__file__).resolve().parent
NEWER = b"This workspace uses a newer format. Update P3 Code before opening it.\n"
INCOMPATIBLE = b"Incompatible workspace format. Check your P3 Code version before opening it.\n"


def image(db):
    # Include directory changes, short-lived names and atomic replacements.
    return {p.name: (s.st_ino, s.st_size, s.st_ctime_ns, s.st_mtime_ns)
            for p in [db, *db.iterdir()] for s in (p.lstat(),)}


def refused(binary, db, command, data=b"", reason=NEWER):
    before = image(db)
    call = subprocess.run([binary, db, *command.split()], input=data, capture_output=True, timeout=5)
    assert (call.returncode, call.stdout, call.stderr) == (2, b"", reason), call
    assert before == image(db), command


def standalone(store, db):
    # The file must still compile directly against the public include tree.
    runpy.run_path(str(HERE.parent / "projects/build.py"))["header_source"]()
    commands = (
        ("workspace-id", b""), ("threads", b""), ("save-layout 2", b""),
        ("capture-crash 57 /synthetic/editor 11", b""), ("drafts 1 save", b"draft"),
        ("thread 1 Codex", b""), ("begin 2", b"prompt"), ("edit 2", b"edit"),
        ("harness claude lean default", b""), ("compact", b""), ("append", b"payload"),
    )
    table = db / "reply_usage.ktb"
    original = table.read_bytes()
    log = db / "log.ktl"
    assert not (db / "lock").exists() and not (db / "sync-id").exists()
    for existing in (False, True):
        if existing:
            (db / "lock").touch(mode=0o600)
        for path, replacement in ((table, b"KTB2" + original[4:]), (log, b"KTL9")):
            path.write_bytes(replacement)
            for command, data in commands:
                refused(store, db, command, data)
            if path == log:
                path.unlink()
            else:
                path.write_bytes(original)
        for changed in (renamed(original), swapped(original), retyped(original)):
            table.write_bytes(changed)
            for command, data in commands:
                refused(store, db, command, data, reason=INCOMPATIBLE)
        table.write_bytes(original[:4] + bytes([original[4] + 1]) + original[5:])
        refused(store, db, "workspace-id", reason=INCOMPATIBLE)
        table.write_bytes(original)
    print(f"format: {len(commands)*10+2} refused commands with no data, identity or lock changes")


def racing_upgrade(store, db, header, diagnostic, name="provider_choices.ktb"):
    path = db / name
    with (db / "lock").open("rb") as lock:
        for command in ("workspace-id", "threads", "compact", "save-layout 2"):
            fcntl.flock(lock, fcntl.LOCK_EX)
            with subprocess.Popen([store, db, *command.split()], stdin=subprocess.DEVNULL,
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE) as task:
                try:
                    task.wait(timeout=0.1)
                    raise AssertionError(f"{command} did not wait for the exclusive writer")
                except subprocess.TimeoutExpired:
                    pass
                finally:
                    path.write_bytes(header)
                    before = image(db)
                    fcntl.flock(lock, fcntl.LOCK_UN)
                out, err = task.communicate(timeout=5)
                assert (task.returncode, out, err) == (2, b"", diagnostic), (command, out, err)
                assert image(db) == before
            path.unlink()

def upgrades(store, db):
    racing_upgrade(store, db, b"KTB2\x02", NEWER)
    racing_upgrade(store, db, renamed(optional("provider_choices")), INCOMPATIBLE)
    racing_upgrade(store, db, retyped(optional("provider_choices")), INCOMPATIBLE)
    racing_upgrade(store, db, optional("provider_choices"), INCOMPATIBLE, "future_choices.ktb")
    racing_upgrade(store, db, b"KTL1" + record([Delete("future_jobs", (3,))]), INCOMPATIBLE, "log.ktl")
    # A compatible open requires no restart, repair or stale format cache.
    result = subprocess.run([store, db, "workspace-id"], capture_output=True, timeout=5, check=True)
    assert result.stdout == (db / "sync-id").read_bytes().hex().encode() + b"\n"
    print("format: twenty upgrades while waiting for the lock and subsequent compatible open passed")


def all_columns(store, db):
    # Keep each field length unchanged so a prefix or span-only check
    # cannot distinguish the old name from its replacement.
    count = 0
    paths = sorted(db.glob("*.ktb"))
    assert len(paths) == 87
    for path in paths + [db / (name + ".ktb") for name in OPTIONAL]:
        original = path.read_bytes() if path.exists() else None
        table = decode(original if original else optional(path.stem))
        for i, name in enumerate(table.columns):
            columns = list(table.columns)
            columns[i] = name[:-1] + next(c for c in "xyzqw" if name[:-1]+c not in columns)
            path.write_bytes(encode(Table(tuple(columns), table.rows)))
            refused(store, db, "workspace-id", reason=INCOMPATIBLE)
            count += 1
        if original is None:
            path.unlink()
        else:
            path.write_bytes(original)
    print(f"format: all {count} individual equal-length field substitutions across 92 tables refused")


def changed_types(store, db):
    total = 0
    for name, fields in typed_tables():
        path = db / f"{name}.ktb"
        original = path.read_bytes() if path.exists() else None
        columns = tuple(fields)
        good = tuple(VALUES[t] for t in fields.values())
        for i, declared in enumerate(fields.values()):
            for kind, value in VALUES.items():
                if kind == declared:
                    continue
                row = (*good[:i], value, *good[i+1:])
                rows = (row,) if total % 2 == 0 else (row, (None,)*len(fields))
                table = Table(columns, rows)
                encoded = encode(table)
                assert decode(encoded) == table
                path.write_bytes(encoded)
                refused(store, db, "workspace-id", reason=INCOMPATIBLE)
                total += 1
        if original is None:
            path.unlink()
        else:
            path.write_bytes(original)
    assert total == 3*424
    print(f"format: {total} wrong kinds across every column, including mixed nulls, refused")


def invalid_spans(store, db):
    # A valid file checksum and target-name bytes are insufficient when
    # an invalid earlier field makes the next name impossible to locate.
    malformed = (
        (b"\x80\x00", b"\0"), (b"\x80"*5, b"\0"),
        (b"\x81\x80\x80\x08", b"\0"), (b"\1", b"\x08"),
        (b"\1", b"\x80"), (b"\1", b"\1" + b"\xff"*10),
        (b"\1", b"\1\x80\0"), (b"\1", b"\2\1"), (b"\1", b"\2" + b"\xff"*5),
        (b"\1", b"\6\x80\x80\x80\x80\x10"), (b"\x10", b"\3"),
        (b"\x10", b"\7"), (b"\1", b"\4" + b"\x81"*11),
        (b"\2", b"\5\0\0\0"), (b"\2", b"\5\0\2\0"),
        (b"\2", b"\x81\0"), (b"\2", b"\x81\3\0\0"),
        (b"\2", b"\x81\x04\0"), (b"\0", b"\1"),
        (b"\1", b"\2\x80\x80\x01"), (b"\1", b"\2\x7e"),
    )
    for height, field in malformed:
        if field[0] == 2:
            path = db / "t3_unsupported.ktb"
            data = b"KTB1\3" + height + b"\5scope" + field + b"\3key\0\5count\0"
        elif field[0] == 6:
            path = db / "preference_receipts.ktb"
            data = (b"KTB1\4" + height + b"\6sender\0\4pair" + field +
                    b"\7request\0\21accepted_provider\0")
        else:
            path = db / "provider_args.ktb"
            data = b"KTB1\2" + height + b"\2id" + field + b"\5value\0"
        original = path.read_bytes() if path.exists() else None
        raw = data + crc32(data).to_bytes(4, "little")
        try:
            decode(raw)
        except ValueError:
            pass
        else:
            raise AssertionError("expected a malformed fixture")
        path.write_bytes(raw)
        refused(store, db, "workspace-id", reason=INCOMPATIBLE)
        if original is None:
            path.unlink()
        else:
            path.write_bytes(original)
    path = db / "provider_args.ktb"
    for final in (b"", b"\x80", b"\x08", b"\x02"):
        data = b"KTB1\2\0\2id\0\5value"+final
        path.write_bytes(data + crc32(data).to_bytes(4, "little"))
        refused(store, db, "workspace-id", reason=INCOMPATIBLE)
    # Omitting the final tag here leaves a valid checksum starting
    # with zero. Without a boundary check it becomes the all-null tag.
    data = encode(Table(("id", "value"), ((260, None),)))[:-5]
    checksum = crc32(data).to_bytes(4, "little")
    assert checksum[0] == 0 and data.endswith(b"value")
    path.write_bytes(data + checksum)
    refused(store, db, "workspace-id", reason=INCOMPATIBLE)
    path.unlink()
    print(f"format: {len(malformed)} malformed spans and five invalid final tags with valid checksums refused")


def usage_migration(store, db):
    path = db / "reply_usage.ktb"
    original = path.read_bytes()
    imported = (HERE / "reference/receipts/reply_usage.ktb").read_bytes()
    table = decode(imported)
    assert table.columns[-1] == "cost_micros" and table.types[-1] == "INTEGER"
    rows = tuple((*row[:-1], None if row[-1] is None else str(row[-1])) for row in table.rows)
    changed = Table(table.columns, rows)
    assert changed.types[-1] == "TEXT" and changed.types[:-1] == table.types[:-1]
    path.write_bytes(imported)
    before = subprocess.run([store, db, "layout"], capture_output=True, timeout=5, check=True)
    assert before.stdout == b"id\n2\n11\n" and not before.stderr
    path.write_bytes(encode(changed))
    assert decode(path.read_bytes()) == changed
    for command in ("layout", "compact", "save-layout 11"):
        refused(store, db, command, reason=INCOMPATIBLE)
    path.write_bytes(imported)
    restored = subprocess.run([store, db, "layout"], capture_output=True, timeout=5, check=True)
    assert restored.stdout == before.stdout and not restored.stderr and path.read_bytes() == imported
    path.write_bytes(original)
    print(f"format: {len(rows)} Rust usage rows, text costs refused and integer costs reopened")


def admission(store, db):
    commands = ("workspace-id", "threads", "save-layout 2", "compact", "append", "table messages 1")
    for existing in (False, True):
        if existing:
            (db / "lock").touch(mode=0o600)
        for i, (path, data) in enumerate(future_files(db), start=1):
            path.write_bytes(data)
            for command in commands:
                refused(store, db, command, b"payload", INCOMPATIBLE)
            path.unlink()
    print(f"format: {2*i*len(commands)} added table and log-only upgrades, no file changes")
    log = db / "log.ktl"
    good = list(changes())
    compatible = b"KTL1" + record([op for pair in good for op in pair])

    def accepted(data):
        log.write_bytes(data)
        before = image(db)
        result = subprocess.run([store, db, "table", "panes", "1"], capture_output=True, timeout=5)
        assert result.returncode == 0 and not result.stderr and result.stdout, result
        assert image(db) == before

    accepted(compatible)
    invalid = []
    for put, delete in good:
        name, row = put.table, put.row
        invalid.extend((Put(name, put.key, row + (None,)), Delete(name, (*delete.key, 2))))
        for j, value in enumerate(row):
            bad = "wrong" if type(value) is int else 42
            invalid.append(Put(name, put.key, (*row[:j], bad, *row[j+1:])))
        invalid.append(Delete(name, ("bad" if type(row[0]) is int else 42, *delete.key[1:])))
    for op in invalid:
        # Later compatible changes cannot make an incompatible record safe.
        log.write_bytes(b"KTL1" + record([op]) + compatible[4:])
        refused(store, db, "workspace-id", reason=INCOMPATIBLE)
    tail = record([Put("future_jobs", 1, (1, "pending"))])
    for size in range(len(tail)):
        accepted(compatible + tail[:size])
    log.write_bytes(compatible + tail)
    refused(store, db, "save-layout 2", reason=INCOMPATIBLE)
    log.unlink()
    print(f"format: {len(good)} log schemas, {len(invalid)} incompatible changes and {len(tail)} torn prefixes")
    for op in (invalid[0], Delete("future_jobs", (1,))):
        refused(store, db, "append", record([op])[12:], b"Incompatible transaction for this workspace.\n")
    (db / "lock").unlink()


def mixed_pages(store, db):
    # Mix inline strings and references of one and several bytes.
    # Fresh values near the page edge exercise the optimized loop.
    rng = Random(20261215)
    path = db / "analysis_cache.ktb"
    original = path.read_bytes()
    columns = decode(original).columns
    for i in range(48):
        options = [str(j) for j in range(130)] + ["π" * 4137, "a" * 4021, "", None]
        rows = tuple((rng.randrange(-(2**63), 2**63), rng.choice(options), "{}")
                     for _ in range(128 + i * 18))
        raw = encode(Table(columns, rows))
        path.write_bytes(raw)
        ok = subprocess.run([store, db, "layout"], capture_output=True, check=True, timeout=5)
        assert ok.stdout == b"id\n2\n11\n" and not ok.stderr
        path.write_bytes(renamed(raw))
        refused(store, db, "save-layout 2", reason=INCOMPATIBLE)
    path.write_bytes(original)
    print("format: 48 mixed page layouts and 48 incompatible trailing names")


def composed(folder, db):
    commands = (
        ("store", "send-target 2 Codex"), ("store", "branch-edit 2"),
        ("store", "watch-lock 2"), ("store", "reports"),
        ("picker", "selection 2"), ("picker", "list"),
        ("statistics", "statistics day 1710072900 UTC"), ("projects", "roots 1"),
        ("rewind", "launch claude lean default " + "f"*32),
    )
    path = db / "reply_usage.ktb"
    incompatible = retyped(path.read_bytes())
    for locked in (False, True):
        if locked:
            (db / "lock").touch(mode=0o600)
        for raw, reason in ((b"KTB9", NEWER), (incompatible, INCOMPATIBLE)):
            path.write_bytes(raw)
            for name, command in commands:
                body = b"edit" if command == "branch-edit 2" else b""
                refused(folder / name, db, command, body, reason)
    print(f"format: {4*len(commands)} composed calls refused without side effects")


def main():
    with tempfile.TemporaryDirectory(dir=sys.argv[2]) as directory:
        db = shutil.copytree(HERE / "reference/store", Path(directory) / "workspace")
        target = Path(sys.argv[1])
        if target.is_dir():
            composed(target, db)
        else:
            admission(target, db)
            all_columns(target, db)
            changed_types(target, db)
            invalid_spans(target, db)
            standalone(target, db)
            upgrades(target, db)
            usage_migration(target, db)
            mixed_pages(target, db)


if __name__ == "__main__":
    main()
