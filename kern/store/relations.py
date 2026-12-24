"""Derive the native relationship checks from the pinned SQLite schema."""
from contextlib import closing
from pathlib import Path
import sqlite3
import sys

from schema_cases import OPTIONAL, typed_tables

HERE = Path(__file__).resolve().parent
SOURCE = HERE / "store.kn"
SCHEMA = HERE.parents[1] / "src/schema.sql"
# A write checks the references to each kind of identity it can allocate.
ROOTS = {"projects": 1, "threads": 2, "messages": 4}
ALL = 8


def constraints(db, fields, name):
    cols = fields[name]
    info = list(db.execute("SELECT name, type, [notnull], pk FROM pragma_table_info(?)", (name,)))
    no_rowid, = db.execute("SELECT wr FROM pragma_table_list WHERE name=?", (name,)).fetchone()
    keys = sum(bool(pk) for _, _, _, pk in info) if no_rowid else 1
    primary = sum(1 << i for i in range(keys))
    required = primary | sum(1 << cols.index(c) for c, _, required, _ in info if required)
    foreign = {}
    for group, index, parent, c, dest in db.execute(
            'SELECT id,seq,"table","from","to" FROM pragma_foreign_key_list(?) ORDER BY id,seq', (name,)):
        source, target = foreign.setdefault((group, parent), ([], []))
        assert index == len(source)
        source.append(cols.index(c))
        if dest is None:
            dest, = db.execute('SELECT name FROM pragma_table_info(?) WHERE pk=?',
                               (parent, index + 1)).fetchone()
        target.append(fields[parent].index(dest))
    references = sorted((p, tuple(a), tuple(b)) for (_, p), (a, b) in foreign.items())
    unique = []
    for key, partial in db.execute('SELECT name,partial FROM pragma_index_list(?) WHERE "unique"=1', (name,)):
        parts = list(db.execute(
            'SELECT name,coll FROM pragma_index_xinfo(?) WHERE key=1 ORDER BY seqno', (key,)))
        columns = tuple(cols.index(c) for c, _ in parts)
        if columns == tuple(range(keys)):
            continue
        mode = 0
        if partial:
            assert key == 'active_incident' and cols[10] == "status"
            assert db.execute("SELECT sql FROM sqlite_schema WHERE name=?", (key,)).fetchone()[0].endswith(
                "WHERE status='open'")
            mode = 1
        collations = [coll for _, coll in parts]
        if set(collations) != {"BINARY"}:
            assert name == "github_views" and collations == ["BINARY", "NOCASE"]
            mode = 2
        unique.append((columns, mode))
    return keys, required, references, sorted(unique)


def args(key, width):
    assert 1 <= len(key) <= width
    return ",".join(map(str, (*key, *([-1] * (width-len(key))))))


def plan():
    fields = {k: list(v) for k, v in typed_tables() if k not in OPTIONAL}
    with closing(sqlite3.connect(":memory:")) as db:
        db.executescript(SCHEMA.read_text())
        schema = {name: constraints(db, fields, name) for name in fields}
    # Load each parent once. Rewind scratch memory after each leaf table.
    parents = {p for _, _, refs, _ in schema.values() for p, _, _ in refs}
    # Tool details are the only dependent of activity. Hold this pair
    # together, then free it before looking up any tickets or usage.
    leaves = sorted(set(schema) - parents)
    assert [name for name, (_, _, refs, _) in schema.items()
            if any(parent == "activity" for parent, _, _ in refs)] == ["tool_details"]
    assert "tool_details" in leaves
    parents.remove("activity")
    masks = {}
    for name, (_, _, refs, _) in schema.items():
        masks[name] = ALL | ROOTS.get(name, 0)
        for p, _, _ in refs:
            masks[name] |= ROOTS.get(p, 0)
    # Sending or editing a user message also updates the prompt catalog.
    masks["prompts"] |= ROOTS["messages"]
    result = ["  proc link_plan(scope,retain) {",
              "    let initial=arena_used;", "    let initial_cells=cells_used;",
              "    let initial_cols=cols_used;", "    let initial_tabs=tabs_used;"]
    done = set()
    while len(done) < len(parents):
        eligible = sorted(n for n in parents - done
                          if all(p == n or p in done for p, _, _ in schema[n][2]))
        assert eligible, "cyclic link plan"
        for name in eligible:
            emit(result, name, schema[name], masks, True)
            done.add(name)
    result.extend(["    let base=arena_used;", "    let used=cells_used;",
                   "    let cols=cols_used;", "    let tabs=tabs_used;", "    var item= -1;"])
    for name in leaves:
        if name == "tool_details":
            emit(result, "activity", schema["activity"], masks, True)
            emit(result, name, schema[name], masks, True)
            result.append("    link_restore(base,used,cols,tabs);")
            continue
        emit(result, name, schema[name], masks, False)
    # Optional Slop tables refer to the same parents as the imported data.
    # Inspect one at a time before releasing those parent images.
    result.append("    if bit(scope,14)!=0 {")
    for call in ("link_choices(link_threads)", "link_retries(link_threads,link_messages)"):
        result.extend([f"      {call};", "      link_restore(base,used,cols,tabs);"])
    # A bound start already holds all three referenced tables below the
    # initial watermark. Drop other parents before loading the ledger.
    restore = "link_restore(initial,initial_cells,initial_cols,initial_tabs);"
    result += [f"      if retain!=0 {{ {restore} }}",
               "      let ledger=link_tickets(link_threads,link_messages,link_reply_turns);",
               "      if retain!=0 { return ledger; }", "    }",
               f"    {restore}", "    return -1;", "  }"]
    return "\n".join(result) + "\n"


def emit(result, name, rules, masks, keep):
    keys, required, refs, unique = rules
    t = f"link_{name}" if keep else "item"
    if keep:
        result.append(f"    var {t}= -1;")
    result.append(f"    if bit(scope,{masks[name]})!=0 {{")
    result.append(f'      {t}=link_load(put(want,0,"{name}"),{keys},{required});')
    for cols, mode in unique:
        result.append(f"      link_unique({t},{args(cols,3)},{mode});")
    for parent, source, target in refs:
        guard = ALL | ROOTS.get(parent, 0)
        call = f"link_ref({t},{args(source,2)},link_{parent},{args(target,2)});"
        result.append(f"      if bit(scope,{guard})!=0 {{ {call} }}")
    if not keep:
        result.append("      link_restore(base,used,cols,tabs);")
    result.append("    }")


if __name__ == "__main__":
    source = SOURCE.read_text()
    expected = plan()
    if sys.argv[1:] == ["--print"]:
        print(expected, end="")
    else:
        assert not sys.argv[1:] and source.count(expected) == 1, "refresh link_plan using relations.py --print"
        print("links: all 87 tables,", expected.count("link_ref("), "references and",
              expected.count("link_unique("), "secondary keys match SQLite")
