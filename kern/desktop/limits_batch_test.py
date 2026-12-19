"""Check the native batch directly with isolated accounts and a gated peer."""
from contextlib import closing
from pathlib import Path
import shutil
from struct import pack, unpack_from
import subprocess
import sys
import tempfile
import time

from codex_limits import Live, approved, profiles, split_profiles
from host import HERE
from limits_profiles_test import profile
from panes_test import ORIGINAL

GATE = '''
if scenario == "gate":
    import time
    (home/"started").touch()
    for attempt in range(800):
        if (home/"release").exists():
            break
        time.sleep(0.01)
    else:
        sys.exit(1)
    scenario = "25"
'''


def run(root, tools, case):
    db = shutil.copytree(ORIGINAL, root/"store")
    peer = root/"peer"
    source = (HERE.parent/"limits/peer.py").read_text()
    peer.write_text(source.replace('if scenario == "wait":', GATE + 'if scenario == "wait":'))
    peer.chmod(0o700)

    def accounts(*args, data=b""):
        return subprocess.run([tools/"accounts", db, *args], input=data, check=True,
                              capture_output=True, timeout=15).stdout

    accounts("import", data=b"=" + profile("First") + profile("Second"))
    first, second = root/"one"/"home", root/"two"/"home"
    for name, home in zip(("First", "Second"), (first, second)):
        home.mkdir(mode=0o700, parents=True)
        (home/"case").write_text("25")
        raw = bytes(home)
        accounts("link-codex", name, "1", data=pack("<I", len(raw)) + raw)
    plan, _ = split_profiles(accounts("limits-plan"))
    rows = profiles(plan)
    with closing(Live(peer, home=root)) as live:
        packet = bytearray(plan + approved(live, rows, [(live.state(r), b"") for r in rows]))
    timeout = "500" if case == "timeout" else "12000"
    cmd = [tools/"limits-batch", tools/"accounts", db, tools/"limits-live", peer, timeout]
    gated = case in ("cancel", "hide", "executable", "ancestor", "replace", "permissions")
    if gated:
        (first/"case").write_text("gate")
    elif case == "timeout":
        (first/"case").write_text("wait")
    elif case == "truncated":
        packet.pop()
    elif case == "flag":
        packet[-32] = 2
    elif case == "skip":
        packet[-32:] = bytes(32)
    elif case == "count":
        packet[4] = 65
    with subprocess.Popen(cmd, cwd="/", env={"SYNTHETIC_BAIT": "private"},
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
        child.stdin.write(packet)
        child.stdin.flush()
        if case == "truncated":
            child.stdin.close()
        if gated:
            for _ in range(800):
                if (first/"started").exists():
                    break
                assert child.poll() is None, case
                time.sleep(0.01)
            else:
                raise AssertionError(case)
            if case == "cancel":
                child.stdin.close()
            elif case == "hide":
                accounts("hide", "Second", str(rows[1].version))
            elif case == "executable":
                peer.rename(root/"old")
                shutil.copy2(root/"old", peer)
            elif case == "ancestor":
                first.parent.rename(root/"old")
                first.parent.symlink_to(root/"old")
            elif case == "replace":
                second.rename(root/"old")
                second.mkdir(mode=0o700)
            elif case == "permissions":
                second.chmod(0o770)
            if case != "cancel":
                (first/"release").touch()
        status = child.wait(timeout=20)
        data = child.stdout.read()
        assert not child.stderr.read() and bytes(root) not in data and b"PRIVATE" not in data
    expected = 3 if gated else 0
    if case in ("count", "truncated", "flag"):
        expected = 64
        assert not (first/"pid").exists()
    if case == "cancel":
        expected = 14
        assert not Path("/proc", (first/"pid").read_text()).exists()
    assert status == expected, (case, status)
    frames = []
    while data:
        index, state, size = unpack_from("<III", data)
        assert size <= 4096 and len(data) >= 12 + size and bool(size) == (state == 2)
        frames.append((index, state))
        data = data[12+size:]
    want = {"skip": [(0, 2)], "timeout": [(0, 7), (1, 2)],
            "replace": [(0, 2)], "permissions": [(0, 2)]}
    assert frames == want.get(case, []), (case, frames)
    assert (second/"pid").exists() == (case == "timeout")


if __name__ == "__main__":
    for test in ("count", "truncated", "flag", "skip", "cancel", "hide", "executable",
                 "ancestor", "replace", "permissions", "timeout"):
        with tempfile.TemporaryDirectory() as directory:
            run(Path(directory), Path(sys.argv[1]).resolve(), test)
        print("PASS", test)
