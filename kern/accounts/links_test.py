"""Exercise versioned Codex homes using only synthetic metadata."""
from contextlib import ExitStack
import fcntl
import json
import struct

from check import (HERE, TOOL, WORK, checkpoint, fixture, image, parse, process,
                   profile, request, rows, setup)
from replay import MAGIC, Put, Table, decode, read, record, render

NAME = "Café 工作"
ARGS = ("exec", "a b", "")
FIRST = '/synthetic/雪 "one"\\two'
SECOND = "/synthetic/two"
DUPLICATE = b"Codex home already linked to another profile"
SELECTOR = b"Review external usage settings before changing the Codex home"
UNSUPPORTED = b"Choose a Codex profile"
HEADER = ("id", "version", "name", "enabled", "home")


def frozen():
    stages = {}
    errors = []
    for line in (HERE / "reference/links.out").read_text().splitlines():
        if line.startswith("@"):
            current = stages[line[1:]] = []
        elif line.startswith("!"):
            errors.append(line[1:].encode())
        else:
            current.append(line)
    stale, = errors
    return stages, stale


REFERENCE, STALE = frozen()


def frame(home):
    raw = home.encode() if isinstance(home, str) else home
    return struct.pack("<I", len(raw)) + raw


def link(db, name, version, home, error=None):
    request(db, "link-codex", name, str(version), data=frame(home), error=error)


def unlink(db, name, version, error=None):
    request(db, "unlink-codex", name, str(version), error=error)


def links(db):
    raw = request(db, "codex-links")
    start, end = b"table codex_links {\n", b"}\n"
    assert raw.startswith(start) and raw.endswith(end)
    t = parse(raw[len(start):-len(end)].decode())
    assert t.columns == HEADER and raw == start + render(t).encode() + end
    listed = rows(db, "list")
    assert tuple(r[:4] for r in t.rows) == tuple(
        (i, v, name, enabled) for i, v, name, cmd, enabled, *_ in listed if cmd == "codex")
    private, public = request(db, "limits-profiles").split(b"\n", 1)
    assert public == request(db, "list")
    homes = [r[-1] for r in t.rows]
    assert json.loads(private) == [[*r, 0 if r[-1] is None else 8 if homes.count(r[-1]) > 1 else 1]
                                   for r in t.rows]
    records = bytearray()
    for i, version, name, enabled, home, state in json.loads(private):
        label, folder = name.encode(), (home or "").encode()
        records += struct.pack("<IqIIII", i, version, enabled, state, len(label), len(folder)) + label + folder
    assert request(db, "limits-plan") == struct.pack("<II", 8+len(records), len(t.rows)) + records + public
    return t.rows


def snapshot(db, stage, versions):
    actual = links(db)
    assert tuple(r[1] for r in actual) == versions
    expected = parse("id name enabled home\n" + "\n".join(REFERENCE[stage])).rows
    assert tuple((i, *rest) for i, _, *rest in actual) == expected


def rust():
    db = fixture(WORK, "links-rust", MAGIC)
    snapshot(db, "defaults", (0,))
    unlink(db, "Codex", 0)
    assert image(db) == MAGIC and not (db / "provider_profiles.ktb").exists()
    request(db, "add", data=profile(NAME, args=ARGS))
    request(db, "hide", NAME, "1")
    snapshot(db, "hidden", (0, 2))
    picker = rows(db, "picker")
    link(db, NAME, 2, FIRST)
    snapshot(db, "linked", (0, 3))
    assert request(db, "get", NAME, "3") == profile(NAME, args=ARGS, home=FIRST)
    tx, = read(image(db)).transactions[-1]
    assert tx == Put("provider_profiles", 1, (6, 3, NAME, "codex", 3, FIRST, None, None))
    unlink(db, NAME, 2, STALE)
    link(db, NAME, 2, FIRST, STALE)
    link(db, "Codex", 0, FIRST, DUPLICATE)
    before = image(db)
    link(db, NAME, 3, FIRST)
    assert image(db) == before
    checkpoint(db)
    link(db, NAME, 3, SECOND)
    snapshot(db, "moved", (0, 4))
    unlink(db, NAME, 4)
    snapshot(db, "unlinked", (0, 5))
    assert request(db, "get", NAME, "5") == profile(NAME, args=ARGS)
    assert picker == rows(db, "picker")
    link(db, "Codex", 0, SECOND)
    checkpoint(db)
    snapshot(db, "reused", (1, 5))
    print("links: six Rust projections, stale save, exact quoting, hidden rebind and safe unlink")


def restrictions():
    db = fixture(WORK, "links-rules", MAGIC)
    configs = [profile("First", "Codex"), profile("Wrapper", "/custom/codex"),
               profile("Legacy", home="/synthetic//./two/"), profile("Other", "claude", home=FIRST),
               profile("File", usage="/synthetic/usage"), profile("Label", label="external"),
               profile("Both", home="/synthetic/old", usage="/synthetic/file", label="old"),
               profile("Empty"), profile("Escapes", home='/synthetic/#}\t\n\r\b\f\x1f\\"')]
    request(db, "import", data=b"=" + b"".join(p[1:] for p in configs))
    request(db, "hide", "Legacy", "1")
    assert tuple(row[0] for row in links(db)) == (3, 5, 6, 7, 8, 9)
    for name in ("First", "Wrapper", "Other"):
        link(db, name, 1, SECOND, UNSUPPORTED)
        unlink(db, name, 1, UNSUPPORTED)
    link(db, "empty", 1, FIRST, b"Unknown provider")
    link(db, "Empty", 1, SECOND, DUPLICATE)
    for name in ("File", "Label", "Both"):
        link(db, name, 1, FIRST, SELECTOR)
    unlink(db, "Both", 1, SELECTOR)
    prior = image(db)
    unlink(db, "File", 1)
    link(db, "Both", 1, "/synthetic/old")
    assert prior == image(db)
    link(db, "Empty", 1, FIRST)
    unlink(db, "Escapes", 1)
    assert links(db)[-1][-1] is None
    checkpoint(db)
    assert request(db, "get", "Both", "1") == configs[6]
    db = fixture(WORK, "links-shared", MAGIC)
    shared = [profile("A", home=FIRST), profile("B", home=SECOND), profile("C", home=FIRST),
              profile("D", "claude", home=SECOND), profile("E", home=FIRST)]
    request(db, "import", data=b"=" + b"".join(p[1:] for p in shared))
    request(db, "hide", "A", "1")
    assert len(links(db)) == 4
    db = fixture(WORK, "links-none", MAGIC)
    request(db, "import", data=profile("Codex", "other"))
    assert links(db) == ()
    db = fixture(WORK, "links-all", MAGIC)
    request(db, "import", data=b"=" + b"".join(profile(str(i))[1:] for i in range(64)))
    link(db, "63", 1, FIRST)
    assert links(db)[-1] == (64, 2, "63", 1, FIRST)
    print("links: exact harness, legacy aliases, selectors, escapes, empty and full tables")


def bad_paths():
    db = fixture(WORK, "links-paths", MAGIC)
    malformed = (b"", b"\1", frame(FIRST)[:-1], frame(SECOND)+b"x", b"\xff"*4, b"/not framed")
    for data in malformed:
        request(db, "link-codex", "Codex", "0", data=data, error=b"")
    for path in (b"", b"/", b"a", b"~/.synthetic", b"//double", b"/here//there", b"/here/",
                 b"/.hidden/.", b"/here/../there", b"/../", b"/\0", b"/line\nbreak", b"/\t",
                 b"/\x7f", "/\x85", b"/\xff", b"/\xc0\x80", b"/" + b"a"*256,
                 ("/" + "x"*255)*16):
        link(db, "Codex", 0, path, b"")
    assert image(db) == MAGIC and not (db / "provider_profiles.ktb").exists()
    longest = ("/" + "x"*255)*15 + "/" + "é"*127
    assert len(longest.encode()) == 4095
    link(db, "Codex", 0, longest)
    assert links(db) == ((1, 1, "Codex", 1, longest),)
    link(db, "Codex", 1, "/.hidden/ ... ")
    assert links(db)[0][-1] == "/.hidden/ ... "
    checkpoint(db)
    row = decode((db / "provider_profiles.ktb").read_bytes()).rows[0]
    cap = 2**63-1
    (db / "log.ktl").write_bytes(MAGIC + record([Put("provider_profiles", 1, (1, cap, *row[2:]))]))
    unlink(db, "Codex", cap, b"Provider version exhausted")
    print("links: invalid frames and paths, UTF-8 byte bounds, component bounds and version exhaustion")


def restart():
    db, _ = setup(WORK, "links-replay", "codex")
    before = {p.name: p.read_bytes() for p in db.glob("*.ktb")}
    old = parse(request(db, "selection", "61").decode()).rows[0]
    link(db, "Codex", 0, FIRST)
    selection, = parse(request(db, "selection", "61").decode()).rows
    assert selection[:4] == old[:4] and selection[4] == 1 and old[-1] == 1 and selection[-1] == 0
    checkpoint(db)
    path = db / "log.ktl"
    unlink(db, "Codex", 1)
    complete = image(db)
    for cut in (5, 15, 16, 17, len(complete)//2, len(complete)-1):
        path.write_bytes(complete[:cut])
        assert links(db)[0][-1] == FIRST
        unlink(db, "Codex", 1)
        assert image(db) == complete
    path.write_bytes(complete[:-1] + bytes([complete[-1] ^ 1]))
    request(db, "codex-links", error=b"store: suspect final record")
    request(db, "limits-profiles", error=b"store: suspect final record")
    request(db, "limits-plan", error=b"store: suspect final record")
    unlink(db, "Codex", 1, b"store: suspect final record")
    path.write_bytes(complete)
    checkpoint(db)
    restored, = parse(request(db, "selection", "61").decode()).rows
    assert restored == (*old[:4], 2, *old[5:])
    assert all((db / name).read_bytes() == raw for name, raw in before.items())
    print("links: torn writes, corrupt log, preset restored and unchanged picker history")


def races():
    for different in (False, True):
        db = fixture(WORK, "links-race-"+str(different), MAGIC)
        request(db, "add", data=profile(NAME))
        request(db, "hide", NAME, "1")
        other = (NAME, "2") if different else ("Codex", "0")
        old = request(db, "codex-links")
        initial = request(db, "limits-profiles")
        with ExitStack() as stack:
            lock = stack.enter_context((db / "lock").open("a"))
            fcntl.flock(lock, fcntl.LOCK_EX)
            writers = [stack.enter_context(process(TOOL, db, "link-codex", *target))
                       for target in (("Codex", "0"), other)]
            reader = stack.enter_context(process(TOOL, db, "codex-links"))
            plan = stack.enter_context(process(TOOL, db, "limits-profiles"))
            for writer, home in zip(writers, (FIRST, FIRST if different else SECOND), strict=True):
                writer.stdin.write(frame(home))
                writer.stdin.close()
            fcntl.flock(lock, fcntl.LOCK_UN)
            assert sorted(p.wait(timeout=15) for p in writers) == [0, 2]
            assert sorted(p.stderr.read() for p in writers) == [b"", (DUPLICATE if different else STALE)+b"\n"]
            out, err = reader.communicate(timeout=15)
            assert reader.returncode == 0 and not err and out in (old, request(db, "codex-links"))
            out, err = plan.communicate(timeout=15)
            assert plan.returncode == 0 and not err and out in (initial, request(db, "limits-profiles"))
        assert len(read(image(db)).transactions) == 3
        assert sum(row[-1] is not None for row in links(db)) == 1
        checkpoint(db)
    print("links: competing stale and duplicate writers with locked readers")


rust()
restrictions()
bad_paths()
restart()
races()
