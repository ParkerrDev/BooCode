"""Replay the actual Store::import_drafts observations through the native CLI."""
from cases import A, B, WORK, call, cases, log, manifest, page, seed, state, unpack


def optional(field):
    return None if field == b"-" else field.decode()


def imports():
    db = WORK / "imports"
    scope = manifest(A, B)
    accepted = refused = 0
    for fields, expected in cases("draft_sync", 170):
        cursor, owner, uid, body, parent = fields[:5]
        initial = []
        if int(owner):
            text = None if body == b"-" else body[1:].decode()
            initial.append((1, int(owner), uid.decode(), text, optional(parent)))
        seed(db, initial)
        rows = []
        for i in range(5, 170, 5):
            seq, project, uid, body, family = fields[i:i+5]
            if not seq:
                break
            key = {b"1": A, b"2": B}.get(project, b"0"*64)
            rows.append((int(seq), key, uid, None if body == b"-" else body[1:],
                         None if family == b"-" else family))
        after = int(cursor)
        data = scope + page(scope, after, rows)
        result = expected.split(b"\n", 1)[0]
        if result.isdigit():
            actual = call(db, "import", after, data=data).strip()
            accepted += 1
            before = log(db)
            assert call(db, "import", after, data=data).strip() == actual and log(db) == before
        else:
            actual = call(db, "import", after, data=data, error=result.decode())
            refused += 1
        assert actual+state(db) == expected, (accepted+refused, actual, result)
    assert accepted+refused == 216
    print(f"sync: Rust import results and durable rows, {accepted} accepted with retry, {refused} rejected")


def exports(reader=call):
    db = WORK / "exports"
    scope = manifest(A)
    count = 0
    for fields, expected in cases("draft_pages", 104):
        if fields[0] != b"export":
            continue
        rows = []
        for i in range(2, 104, 3):
            project, body, family = fields[i:i+3]
            if not project:
                break
            index = len(rows)
            text = None if body == b"-" else body[1:].decode()
            # The page selection oracle uses short labels and even links
            # tombstones. Only valid live links can enter the real store.
            link = family.decode()*32 if family != b"-" and text else None
            rows.append((index+1, int(project), f"{index:032x}", text, link))
        seed(db, rows)
        cursor = int(fields[1])
        if cursor < 0:
            assert reader(db, "export", cursor, data=scope, error=expected.decode()) == expected
        else:
            result = unpack(reader(db, "export", cursor, data=scope), scope, cursor)
            assert [r[0] for r in result] == list(map(int, expected.splitlines()))
            for seq, key, uid, body, family in result:
                _, project, name, text, link = rows[seq-1]
                assert key == A and project == 1 and uid == name.encode()
                assert body == (text.encode() if text else None)
                assert family == (link.encode() if link else None)
        count += 1
    assert count == 30
    print("sync: 30 Rust export selections including row and byte boundaries")


if __name__ == "__main__":
    imports()
    exports()
