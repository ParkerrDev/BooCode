"""Differential quota host tests. Every executable and profile here is synthetic."""
from contextlib import closing, contextmanager
from pathlib import Path
from struct import pack, unpack
import shutil
import subprocess
import sys
import tempfile
import time

import codex_limits as legacy
from limits_batch_test import GATE, HERE, ORIGINAL, profile


class Fixture:
    def __init__(self, tools, root, scenarios):
        self.tools = tools
        self.root = root
        self.db = shutil.copytree(ORIGINAL, root / "store")
        self.peer = root / "peer"
        text = (HERE.parent / "limits/peer.py").read_text()
        self.peer.write_text(text.replace('if scenario == "wait":', GATE + 'if scenario == "wait":'))
        self.peer.chmod(0o700)
        (root / "build").symlink_to(tools, target_is_directory=True)
        self.accounts("import", data=b"=" + b"".join(profile(f"Local{i}") for i in range(len(scenarios)))
                      + profile("Spare") + profile("Unaffected", "other"))
        self.homes = []
        for i, scenario in enumerate(scenarios):
            home = root / "homes" / str(i) / "private"
            home.mkdir(mode=0o700, parents=True)
            (home / "case").write_text(str(scenario))
            self.homes.append(home)
            self.link(f"Local{i}", home)

    def link(self, name, home):
        self.accounts("link-codex", name, "1", data=pack("<I", len(bytes(home))) + bytes(home))

    def accounts(self, *args, data=b""):
        return subprocess.run([self.tools / "accounts", self.db, *args], input=data, check=True,
                              capture_output=True, timeout=15).stdout

    @contextmanager
    def worker(self, timeout=6000, offline=False, base=None, program=None):
        approved = ("-", "-") if offline else (base or self.root / "homes", program or self.peer)
        cmd = [self.tools / "limits-host", self.tools, self.db, *approved, str(timeout)]
        with subprocess.Popen(cmd, cwd="/", env={"SYNTHETIC_BAIT": "secret"},
                              stdin=-1, stdout=-1, stderr=-1) as proc:
            self.proc = proc
            try:
                yield
            finally:
                proc.stdin.close()
                proc.wait(timeout=10)
                errors = proc.stderr.read()
                assert not errors, (proc.returncode,errors)

    def request(self, stamp=123, target=0):
        self.proc.stdin.write(pack("<II", stamp, target))
        self.proc.stdin.flush()

    def frame(self, expected):
        hdr = self.proc.stdout.read(8)
        assert len(hdr) == 8, (hdr, self.proc.poll())
        size, status = unpack("<II", hdr)
        assert status == expected and 0 <= size <= 800000 and bool(size) == (status != 3), (size, status)
        frame = self.proc.stdout.read(size)
        assert len(frame) == size and bytes(self.root) not in frame and b"PRIVATE" not in frame
        assert b"secret" not in frame and b"CODEX_HOME" not in frame
        return frame

    def page(self, stamp, target, public, rows=(), results=(), offline=False):
        head = pack("<5I", stamp, target, 0 if offline else 2, len(public), len(rows))
        records = b"".join(pack("<IqII", row.number, row.version, state, len(reading)) + reading
                           for row, (state, reading) in zip(rows, results, strict=True))
        return subprocess.run([self.tools / "limits-page"], input=head + public + records, check=True,
                              capture_output=True, timeout=15).stdout

    def compare(self, live, stamp, target):
        prev = legacy.HERE
        try:
            legacy.HERE = self.root
            batch = legacy.Batch(live, lambda: self.accounts("limits-plan"), self.db)
            values = list(batch.results)
            public = batch.validate()
            batch.start()
            if batch.future:
                batch.future.result(timeout=30)
                batch.finish()
        finally:
            legacy.HERE = prev
        completed = [i for i, (s, _) in enumerate(values) if s == 1]
        self.request(stamp, target)
        def check(final):
            actual = self.frame(2 if final else 1)
            expected = self.page(stamp, target, public, batch.rows, values)
            assert actual == expected, (actual[:900], expected[:900])
        check(not completed)
        for i in completed:
            values[i] = batch.results[i]
            check(i == completed[-1])
        return [int(s) for s, _ in values]


def parity(f):
    f.accounts("hide", "Local1", "2")
    with closing(legacy.Live(f.peer, home=f.root / "homes", timeout_ms=1000)) as live, f.worker(1000):
        assert f.compare(live, 0, 65) == [2, 2, 3, 4, 5, 6, 6, 5, 5, 5, 7, 0]
        assert b'"Local1" "codex" 0 1' in f.page(0, 0, f.accounts("list"), offline=True)
        for home in f.homes:
            assert not Path("/proc", (home/"pid").read_text()).exists()
        (f.homes[0] / "case").write_text("97")
        f.homes[1].chmod(0o770)
        f.homes[2].rename(f.root / "old")
        f.homes[2].mkdir(mode=0o700)
        new = f.root / "homes/new"
        new.mkdir(mode=0o700)
        f.link("Spare", new)
        assert f.compare(live, 4294967295, 1) == [2, 8, 8, 4, 5, 6, 6, 5, 5, 5, 7, 8]
        assert not (new/"pid").exists() and not (f.homes[2]/"pid").exists()
        f.peer.rename(f.root/"original")
        shutil.copy2(f.root/"original", f.peer)
        assert f.compare(live, 123, 0) == [8] * 12


def gated(f, case):
    a, b = f.homes
    with f.worker():
        f.request()
        f.frame(1)
        for _ in range(700):
            if (a / "started").exists():
                break
            assert f.proc.poll() is None
            time.sleep(.01)
        else:
            raise AssertionError(case)
        if case == "permission":
            b.chmod(0o770)
        if case == "replace":
            b.rename(f.root/"old")
            b.mkdir(mode=0o700)
        if case == "ancestor":
            a.parent.rename(f.root / "prev")
            a.parent.symlink_to(f.root / "prev")
        if case == "executable":
            f.peer.rename(f.root / "old")
            shutil.copy2(f.root / "old", f.peer)
        if case == "hide":
            f.accounts("hide", "Local1", "2")
        if case == "cancel":
            f.proc.stdin.close()
        elif case == "overlap":
            f.request(987, 3)
        else:
            (a / "release").touch()
            f.frame(3)
        aborted = case in ("cancel", "overlap")
        assert f.proc.wait(timeout=5) == (14 if aborted else 3)
        assert not f.proc.stdout.read() and not (b/"pid").exists()
        assert not Path("/proc", (a/"pid").read_text()).exists()
    if aborted:
        (a/"case").write_text("72")
        with f.worker():
            f.request(987, 3)
            f.frame(1)
            f.frame(1)
            final = f.frame(2)
            assert b'"5h" 72 ' in final and b'"5h" 25 ' not in final and b"987 1 3" in final


def offline(f):
    with f.worker(offline=True):
        for stamp, target in ((0, 65), (38, 0)):
            f.request(stamp, target)
            assert f.frame(2) == f.page(stamp, target, f.accounts("list"), offline=True)
    assert f.proc.returncode == 0
    with f.worker(base=f.root / "hom"):
        f.request()
        assert b"1 2 8\n" in f.frame(2)
    for opts in ({"timeout": 0}, {"timeout": 20001}, {"program": "-"}, {"base": "-"}):
        with f.worker(**opts):
            assert f.proc.wait(timeout=3) == 64
    for msg in (pack("<II", 1, 66), b"12345"):
        with f.worker():
            f.proc.stdin.write(msg)
            f.proc.stdin.close()
            assert f.proc.wait(timeout=3) == 64 and not f.proc.stdout.read()
    with f.worker(program=f.root / "missing"):
        f.request()
        f.frame(3)
        assert f.proc.wait(timeout=3) == 3
    assert not (f.homes[0]/"pid").exists()


if __name__ == "__main__":
    for case in ("offline", "cancel", "overlap", "permission", "replace", "ancestor", "executable", "hide", "parity"):
        with tempfile.TemporaryDirectory() as name:
            scenarios = ("gate", "45")
            if case == "parity":
                scenarios = ("25", "split", "anon", "apikey", "missing", "error", "invalid", "bad", "flood", "notify", "wait")
            f = Fixture(Path(sys.argv[1]).resolve(), Path(name), scenarios)
            if case == "offline":
                offline(f)
            elif case == "parity":
                parity(f)
            else:
                gated(f, case)
        print("PASS quota host", case, flush=True)
