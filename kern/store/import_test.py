"""Run the actual SQLite importer on disposable stores and inspect the Slop files."""
from contextlib import ExitStack, closing, contextmanager
from pathlib import Path
import os
import signal
import sqlite3
import stat
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import sleep

sys.path.insert(0, os.environ["KERN_TREE"])
from forms.log import MAGIC, Delete, Put, record
from forms.storage import decode


BINARY = Path(sys.argv[1]).resolve()
BASE = "CREATE TABLE a(id INTEGER PRIMARY KEY, t TEXT); INSERT INTO a VALUES (1,'before');"


def invoke(db, out, code=0, error=b""):
    p = subprocess.run([BINARY, db, out], cwd=db.parent, capture_output=True, timeout=20)
    assert p.returncode == code and not p.stdout, p
    if error:
        assert error in p.stderr, p
        if code == 78:
            assert len(p.stderr.splitlines()) == 1
    else:
        assert not p.stderr, p


def contents(folder):
    return {p.name: (p.stat().st_ino, p.read_bytes()) for p in folder.iterdir() if p.is_file()}


def assert_private(directory):
    assert stat.S_IMODE(directory.stat().st_mode) == 0o700
    for image in directory.iterdir():
        assert image.is_file() and stat.S_IMODE(image.stat().st_mode) == 0o600


def errors(root, current):
    db = root / "source.db"
    out = root / "new"
    for statement, code, message in (
        (f"PRAGMA user_version={current+1}", 78, b"compatible version"),
        ("PRAGMA user_version=-1", 78, b"compatible version"),
        ("CREATE TABLE z(value); INSERT INTO z VALUES ('x'),(1)", 1, b"mixes storage classes"),
        ("CREATE TABLE z(i, j AS (i+1))", 1, b"generated column"),
        ("CREATE TABLE z(value TEXT); INSERT INTO z VALUES (char(0))", 1, b"text with NUL"),
    ):
        with closing(sqlite3.connect(db)) as c:
            c.executescript(BASE + statement)
        before = contents(root)
        invoke(db, out, code, message)
        assert contents(root) == before and list(root.iterdir()) == [db]
        db.unlink()
    with closing(sqlite3.connect(db)) as c:
        c.executescript("BEGIN;"+"".join(f"CREATE TABLE tab{i}(x);" for i in range(4097))+"COMMIT;")
    before = contents(root)
    invoke(db, out, 1, b"too many tables")
    assert contents(root) == before and list(root.iterdir()) == [db]
    print("import: future and negative versions, three late failures and 4097 tables left no output")


def existing(root):
    db = root / "input.db"
    with closing(sqlite3.connect(db)) as c:
        c.executescript(BASE + "CREATE TABLE sqlitex(i); INSERT INTO sqlitex VALUES(7);")
    original = contents(root)
    invoke(db, "relative")
    out = root / "relative"
    assert_private(out)
    assert decode((out / "sqlitex.ktb").read_bytes()).rows == ((1, 7),)
    placed = contents(out)
    for _ in range(2):
        invoke(db, out, 1, b"new directory")
        assert contents(out) == placed and contents(root) == original
    alias = root / "link"
    alias.symlink_to(root / "missing")
    invoke(db, alias, 1, b"new directory")
    assert alias.is_symlink() and not alias.exists()
    print("import: relative destination, sqlite prefix, private modes, repeated calls and dangling link")


@contextmanager
def paused(db, out, start="a", last="z"):
    # Wait for the first actual table, then stop this child while it writes
    # a large image. Never infer a live process from a file alone.
    with subprocess.Popen([BINARY, db, out], stdout=subprocess.PIPE, stderr=subprocess.PIPE) as p:
        try:
            for _ in range(4000):
                assert p.poll() is None, "import ended before staging could be observed"
                first = next(out.parent.glob(f".p3-import-*/{start}.ktb"), None)
                if first and first.stat().st_size:
                    break
                sleep(0.002)
            else:
                raise AssertionError("no staged import")
            p.send_signal(signal.SIGSTOP)
            for _ in range(1000):
                pid, status = os.waitpid(p.pid, os.WUNTRACED | os.WNOHANG)
                if pid:
                    assert os.WIFSTOPPED(status)
                    break
                sleep(0.002)
            else:
                raise AssertionError("could not pause import")
            assert not out.exists() and not (first.parent / f"{last}.ktb").exists()
            assert_private(first.parent)
            yield p, first.parent
        finally:
            if p.poll() is None:
                p.kill()
                p.wait(timeout=5)


def resume(child, success=True):
    child.send_signal(signal.SIGCONT)
    out, err = child.communicate(timeout=20)
    assert not out and child.returncode == (0 if success else 1), (child.returncode, err)
    if success:
        assert not err
    else:
        assert b"without replacing OUT" in err


def competing(root, current):
    db = root / "source.db"
    out = root / "new"
    with closing(sqlite3.connect(db)) as c:
        c.executescript("PRAGMA journal_mode=WAL;" + BASE + f"PRAGMA user_version={current};"
                        "CREATE TABLE b(big BLOB); INSERT INTO b VALUES(zeroblob(4194304));"
                        "CREATE TABLE z(seq INTEGER); INSERT INTO z VALUES(1);")
        with paused(db, out) as (p, stage):
            c.executescript("BEGIN IMMEDIATE; UPDATE a SET t='after'; UPDATE z SET seq=2;"
                            f"PRAGMA user_version={current+1}; COMMIT;")
            resume(p)
        assert not stage.exists()
        assert_private(out)
        assert decode((out / "a.ktb").read_bytes()).rows == ((1, "before"),)
        assert decode((out / "z.ktb").read_bytes()).rows == ((1, 1),)
        assert c.execute("SELECT seq FROM z").fetchone() == (2,)
        wal = root / "source.db-wal"
        saved = db.read_bytes(), wal.read_bytes()
        invoke(db, root / "future", 78, b"compatible version")
        assert not (root / "future").exists()
        assert (db.read_bytes(), wal.read_bytes()) == saved
        c.execute(f"PRAGMA user_version={current}")
    before = contents(root)
    raced = root / "raced"
    with paused(db, raced) as (p, stage):
        raced.mkdir()
        inode = raced.stat().st_ino
        resume(p, False)
    assert not stage.exists() and not list(raced.iterdir()) and inode == raced.stat().st_ino
    interrupted = root / "interrupted"
    with paused(db, interrupted) as (p, stage):
        p.kill()
        assert p.wait(timeout=5) == -signal.SIGKILL
    assert not interrupted.exists()
    remaining = contents(stage)
    assert_private(stage)
    invoke(db, interrupted)
    assert decode((interrupted / "a.ktb").read_bytes()).rows == ((1, "after"),)
    assert decode((interrupted / "z.ktb").read_bytes()).rows == ((1, 2),)
    assert contents(stage) == remaining
    # SQLite can open a WAL database for reading by creating an empty
    # log and a shared-memory index. Neither file belongs to the importer.
    after = contents(root)
    assert set(after) - set(before) <= {"source.db-wal", "source.db-shm"}
    assert all(after[name] == record for name, record in before.items())
    if wal.name not in before and wal.exists():
        assert wal.stat().st_size == 0
    print("import: consistent WAL snapshot, directory collision, killed import and independent retry")


def run_cli(cli, root, *args, code=78):
    run = subprocess.run([cli, *args], cwd=root, env={"OMARCHYCODE_HOME": str(root)},
                         stdin=subprocess.DEVNULL, capture_output=True, timeout=10)
    assert run.returncode == code, (args, run)
    if code == 78:
        assert b"compatible version" in run.stderr and len(run.stderr.splitlines()) == 1, run
        assert not run.stdout


def declarations(cli, current):
    src = Path(__file__).resolve().parents[2] / "src"
    original = (src / "schema.sql").read_text() + (src / "catalog.sql").read_text()
    cases = [
        ("cost_micros INTEGER", "cost_micros TEXT"),
        ("name TEXT NOT NULL, roots", "name TEXT, roots"),
        ("roots TEXT NOT NULL", "roots TEXT NOT NULL DEFAULT 'remote'"),
        ("'user','assistant','error'", "'user','assistant','error','agent'"),
        ("AFTER INSERT ON threads WHEN NEW.parent IS NOT NULL",
         "AFTER INSERT ON threads WHEN NEW.parent IS NULL"),
        ("projects ON DELETE CASCADE", "projects ON DELETE RESTRICT"),
        ("transcript ON messages(thread,id)", "transcript ON messages(id,thread)"),
        ("AND reusable(NEW.body)", "AND 1"),
        ("CREATE TABLE IF NOT EXISTS projects(", "CREATE TABLE IF NOT EXISTS Projects("),
    ]
    variants = []
    for old, new in cases:
        assert old in original
        variants.append(original.replace(old, new, 1))
    for addition in (
        "CREATE TABLE jobs(id INTEGER PRIMARY KEY)",
        "CREATE VIEW future AS SELECT id FROM projects",
        "CREATE INDEX new_index ON projects(roots)",
        "CREATE TRIGGER extra AFTER INSERT ON projects BEGIN SELECT 1; END",
    ):
        variants.append(original + addition + ";")
    for ddl in variants:
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            db = root / "state.db"
            with closing(sqlite3.connect(db)) as con:
                con.executescript(ddl + f"PRAGMA user_version={current};")
            saved = contents(root)
            invoke(db, root / "out", 78, b"compatible version")
            for args in (("status",), ("alerts", "watch")):
                run_cli(cli, root, *args)
                assert contents(root) == saved and list(root.iterdir()) == [db]
    print(f"import: {len(variants)} changed declarations refused by importer, status and alerts")

    for change in ("DROP TABLE tool_details", "DROP TRIGGER remember", "DROP INDEX transcript"):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            db = root / "state.db"
            with closing(sqlite3.connect(db)) as con:
                con.executescript(original + f"PRAGMA user_version={current};" + change)
            saved = contents(root)
            invoke(db, root / "out", 78, b"compatible version")
            assert contents(root) == saved and not (root / "out").exists()
            run_cli(cli, root, "status", code=0)
            invoke(db, root / "out")
            assert len(list((root / "out").glob("*.ktb"))) == 87
    print("import: incomplete tables, triggers and indexes require a successful Rust upgrade first")


def domain_cases():
    prefix = "INSERT INTO reply_usage(message,model,harness,at,cost_micros) VALUES(1,'m','codex',0,"
    checks = [
        ("INSERT INTO reply_context VALUES(1,-1,0)", "reply_context"),
        ("INSERT INTO reply_context VALUES(1,100000001,1)", "reply_context"),
        ("INSERT INTO reply_context VALUES(1,0,2)", "reply_context"),
        ("INSERT INTO harness_modes VALUES('codex',3)", "harness_modes"),
        ("INSERT INTO harness_modes VALUES('future',1)", "harness_modes"),
        ("INSERT INTO plan_fees VALUES('private-marker',-1)", "plan_fees"),
        ("UPDATE messages SET role='private-marker'", "messages"),
        ("UPDATE threads SET status='future'", "threads"),
        ("INSERT INTO preference_receipts VALUES(1,zeroblob(31),zeroblob(16),1)", "preference_receipts"),
        ("INSERT INTO conversation_branches VALUES(1,1,1,1,1,'branch')", "conversation_branches"),
        ("INSERT INTO panes VALUES(4,1)", "panes"),
        (prefix + "-1)", "reply_usage"),
    ]
    cases = [(sql, b"constraints", table.encode()) for sql, table in checks]
    cases += [
        (prefix + "'private-marker')", b"storage class", b"cost_micros"),
        (prefix + "0.25)", b"storage class", b"cost_micros"),
        ("INSERT INTO prompts VALUES(1,x'4142')", b"storage class", b"prompts"),
        ("INSERT INTO disabled VALUES(NULL)", b"required value", b"disabled"),
        ("INSERT INTO reply_context VALUES(404,0,0)", b"missing reference", b""),
        ("INSERT INTO threads(id,project,provider) VALUES(2,404,'Codex')", b"missing reference", b""),
        ("INSERT INTO prompts VALUES(1,CAST(x'fe' AS TEXT))", b"utf-8", b""),
        ("INSERT INTO prompts VALUES(1,'private-marker' || char(0))", b"NUL", b""),
    ]
    return cases


def domains(root, current):
    src = Path(__file__).resolve().parents[2] / "src"
    db = root / "state.db"
    with closing(sqlite3.connect(db)) as con:
        con.create_function("reusable", 1, lambda _: 1)
        con.executescript("BEGIN;" + (src / "schema.sql").read_text() +
                          (src / "catalog.sql").read_text() + f"PRAGMA user_version={current};" +
                          """INSERT INTO projects VALUES(1,'original','[]',NULL);
                             INSERT INTO threads(id,project,provider) VALUES(1,1,'Codex');
                             INSERT INTO messages VALUES(1,1,'assistant','private-marker',NULL);
                             COMMIT;""")
    seed = db.read_bytes()
    cases = domain_cases()
    for statement, message, name in cases:
        db.write_bytes(seed)
        with closing(sqlite3.connect(db)) as con:
            con.create_function("reusable", 1, lambda _: 1)
            con.executescript("PRAGMA foreign_keys=OFF; PRAGMA ignore_check_constraints=ON;" + statement)
        before = contents(root)
        run = subprocess.run([BINARY, db, root / "out"], capture_output=True, timeout=20)
        assert run.returncode == 1 and not run.stdout, (statement, run)
        assert message in run.stderr and name in run.stderr, (statement, run)
        assert b"private-marker" not in run.stderr
        assert contents(root) == before and list(root.iterdir()) == [db]
    db.write_bytes(seed)
    with closing(sqlite3.connect(db)) as con:
        con.executescript("""
          INSERT INTO reply_context VALUES(1,100000000,0);
          INSERT INTO reply_usage(message,model,harness,at,cost_micros) VALUES
            (1,'a','codex',0,NULL),(1,'b','codex',0,0),(1,'c','codex',0,9223372036854775807);
          INSERT INTO preference_receipts VALUES(1,zeroblob(32),zeroblob(16),NULL);
          INSERT INTO t3_work VALUES(1,1,'test','test','paused','',NULL,0.25);
          INSERT INTO t3_work VALUES(2,1,'test2','test','paused','',NULL,0);
        """)
    before = db.read_bytes()
    db.chmod(0o400)
    out = root / "out"
    invoke(db, out)
    assert db.read_bytes() == before and stat.S_IMODE(db.stat().st_mode) == 0o400
    assert [r[-1] for r in decode((out / "reply_usage.ktb").read_bytes()).rows] == [None, 0, 2**63-1]
    assert [r[-1] for r in decode((out / "t3_work.ktb").read_bytes()).rows] == [0.25, 0.0]
    assert decode((out / "preference_receipts.ktb").read_bytes()).rows == ((1,bytes(32),bytes(16),None),)
    print(f"import: {len(cases)} invalid rows refused, read-only boundary values and missing usage kept")
    db.chmod(0o600)
    workspace_race(root, db)


def native_attachment(root, out, payload):
    # Hex rendering the blob alone fills the reference reader's 8 MiB text
    # budget. Reopen the binary with the actual P3 reader and rewrite it.
    store = root / "store"
    source = Path(__file__).with_name("store.kn")
    subprocess.run([os.environ["SLOP"], "--json", "build", source, "--io", "--files",
                    "--include", os.environ["KERN_TREE"], "-o", store], check=True, timeout=60)
    image = out / "attachments.ktb"
    log = out / "log.ktl"
    small = (2, 1, "test", "second", "test", 3, b"end")
    assert not log.exists()
    for change in (Put("attachments", 1, small), Delete("attachments", (1,))):
        assert image.read_bytes().count(payload) == 1
        log.write_bytes(MAGIC + record([change]))
        subprocess.run([store, out, "compact"], check=True, timeout=30)
        assert log.read_bytes() == MAGIC
    assert decode(image.read_bytes()).rows == (small,)


def workspace_race(root, db):
    out = root / "race"
    with closing(sqlite3.connect(db)) as con:
        payload = bytes(range(256)) * 16384
        con.execute("PRAGMA journal_mode=WAL")
        con.execute("INSERT INTO attachments VALUES(1,1,'test','file','test',?,?)",
                    (len(payload), payload))
        con.commit()
        with paused(db, out, "activity", "reply_context") as (proc, stage):
            con.executescript("""
              PRAGMA ignore_check_constraints=ON;
              UPDATE reply_context SET tokens=-1;
            """)
            resume(proc)
        assert not stage.exists()
        assert decode((out / "reply_context.ktb").read_bytes()).rows == ((1,100000000,0),)
        wal = root / "state.db-wal"
        saved = db.read_bytes(), wal.read_bytes()
        invoke(db, root / "refused", 1, b"reply_context")
        assert (db.read_bytes(), wal.read_bytes()) == saved
        assert not (root / "refused").exists() and not list(root.glob(".p3-import-*"))
    native_attachment(root, out, payload)
    print("import: isolated WAL snapshot, invalid next export blocked, 4 MiB native attachment replayed")


def watcher_changes(cli, root):
    env = {"PATH": str(root / "empty-bin"), "OMARCHYCODE_HOME": str(root)}
    run_cli(cli, root, "status", code=0)
    path = root / "state.db"
    with ExitStack() as stack:
        children = {}
        try:
            for kind in ("alerts", "upstream"):
                children[kind] = stack.enter_context(subprocess.Popen(
                    [cli, kind, "watch"], cwd=root, env=env, stdin=subprocess.DEVNULL,
                    stdout=subprocess.PIPE, stderr=subprocess.PIPE))
            for _ in range(500):
                if all((root / (lock + ".lock")).exists()
                       for lock in ("actions", "reviews", "ports", "upstream")):
                    break
                sleep(0.02)
            else:
                raise AssertionError("watchers did not enter the first poll")
            sleep(0.2)
            assert all(p.poll() is None for p in children.values())
            with closing(sqlite3.connect(path)) as db:
                db.execute("CREATE TABLE future(id INTEGER PRIMARY KEY)")
                db.commit()
            before = path.read_bytes()
            for kind, proc in children.items():
                out, err = proc.communicate(timeout=20)
                assert proc.returncode == 78 and not out, (kind, proc.returncode, err)
                assert err.count(b"compatible version") == 1, (kind, err)
            assert path.read_bytes() == before
        finally:
            for proc in children.values():
                if proc.poll() is None:
                    proc.kill()
                    proc.wait(timeout=5)
    print("watchers: alerts and upstream each exited once with 78 after a live schema change")


def legacy_refusal(cli):
    src = Path(__file__).resolve().parents[2] / "src"
    schema = (src / "schema.sql").read_text() + (src / "catalog.sql").read_text()
    for version, change in (
        (3, "ALTER TABLE name_formats ADD COLUMN future TEXT DEFAULT 'keep'"),
        (2, "DROP TRIGGER remember; CREATE TRIGGER remember AFTER INSERT ON messages BEGIN SELECT 1; END"),
    ):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            db = root / "state.db"
            with closing(sqlite3.connect(db)) as con:
                con.executescript(schema + f"PRAGMA user_version={version};" + change)
            saved = contents(root)
            invoke(db, root / "out", 78, b"compatible version")
            run_cli(cli, root, "status")
            assert contents(root) == saved and list(root.iterdir()) == [db]
    print("import: unknown legacy columns and trigger bodies survived refused upgrades")


def racing_upgrade(cli, root):
    db = root / "state.db"
    run_cli(cli, root, "status", code=0)
    with closing(sqlite3.connect(db)) as con:
        for sql, status in (("", 0), ("PRAGMA user_version=5;", 78),
                            ("PRAGMA user_version=4; CREATE TABLE future(id);", 78)):
            con.executescript(sql + "BEGIN IMMEDIATE;")
            run_cli(cli, root, "status", code=status)
            con.rollback()
        con.executescript("DROP TABLE future; DELETE FROM projects; BEGIN IMMEDIATE; CREATE TABLE newer(id);")
        with subprocess.Popen([cli, "status"], cwd=root, env={"OMARCHYCODE_HOME": str(root)},
                              stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                              stderr=subprocess.PIPE) as child:
            sleep(0.15)
            assert child.poll() is None
            con.commit()
            saved = (db.read_bytes(), (root / "state.db-wal").read_bytes())
            out, err = child.communicate(timeout=10)
            assert child.returncode == 78 and not out and b"compatible version" in err, err
            invoke(db, root / "out", 78, b"compatible version")
            assert not (root / "out").exists()
            assert saved == (db.read_bytes(), (root / "state.db-wal").read_bytes())
            assert con.execute("SELECT count(*) FROM projects").fetchone() == (0,)
    print("import: busy reads, two busy refusals and a schema change before project recovery")


def history(cli, repo, pin, projects):
    def git(*args):
        return subprocess.check_output(["git", "-C", repo, *args], timeout=20, text=True)

    revisions = git("rev-list", "--reverse", pin, "--", "src/schema.sql", "src/catalog.sql").split()
    assert revisions and revisions[0].startswith("9e51313")
    for rev in revisions:
        schema = git("show", rev + ":src/schema.sql")
        catalog = "" if rev == revisions[0] else git("show", rev + ":src/catalog.sql")
        if "SCHEMA_VERSION: i64 = 4;" in git("show", rev + ":src/store.rs"):
            catalog += "\nPRAGMA user_version=4;"
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            db = root / "state.db"
            with closing(sqlite3.connect(db)) as con:
                con.executescript(schema + "\n" + catalog)
                con.execute("INSERT INTO projects(id,name,roots) VALUES(1,'original','[]')")
                con.execute("INSERT INTO prompts(body) VALUES('preserved')")
                con.commit()
            run_cli(cli, root, "status", code=0)
            invoke(db, root / "out")
            assert len(list((root / "out").glob("*.ktb"))) == 87, rev
            assert decode((root / "out/projects.ktb").read_bytes()).rows[0][1] == "original"
            assert decode((root / "out/prompts.ktb").read_bytes()).rows[0][1] == "preserved"
            subprocess.run([projects, root / "out", "check-format"], check=True, timeout=10)
    print(f"import: {len(revisions)} shipped schema and catalog revisions kept projects and prompts")


if __name__ == "__main__":
    cli = Path(sys.argv[3]).resolve()
    source = Path(sys.argv[2]).resolve()
    with closing(sqlite3.connect(source.as_uri()+"?mode=ro", uri=True)) as db:
        version, = db.execute("PRAGMA user_version").fetchone()
    assert version > 0
    declarations(cli, version)
    legacy_refusal(cli)
    with TemporaryDirectory() as folder:
        racing_upgrade(cli, Path(folder))
    with TemporaryDirectory() as folder:
        domains(Path(folder), version)
    if len(sys.argv) == 7:
        history(cli, *sys.argv[4:])
    else:
        with TemporaryDirectory() as folder:
            watcher_changes(cli, Path(folder))
    with TemporaryDirectory() as folder:
        errors(Path(folder), version)
    with TemporaryDirectory() as folder:
        existing(Path(folder))
    with TemporaryDirectory() as folder:
        competing(Path(folder), version)
