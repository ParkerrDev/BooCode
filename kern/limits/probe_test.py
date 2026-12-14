"""Read-only protocol and cancellation tests with isolated synthetic homes."""
from pathlib import Path
import os
import subprocess
import sys
from tempfile import TemporaryDirectory

PEER = Path(__file__).with_name("peer.py").resolve()
PROBE = Path(sys.argv[1]).resolve()


def check(base, scenario, status, cancel=False):
    home = base/("cancel" if cancel else scenario)
    home.mkdir()
    (home/"case").write_text(scenario)
    env = dict(CODEX_HOME=str(home), SYNTHETIC_BAIT="PRIVATE", OPENAI_API_KEY="PRIVATE")
    ms = "300" if scenario == "wait" and not cancel else "8000"
    with subprocess.Popen([PROBE, "Work", "0", PEER, ms], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=env) as p:
        if cancel:
            p.stdin.close()
        code = p.wait(timeout=4)
        data, errors = p.stdout.read(), p.stderr.read()
    assert code == status and b"PRIVATE" not in data+errors, (scenario,code,errors,data[:60])
    if code:
        assert not data
    else:
        assert b'0 "Work" 0 1 "Pro" "Current" 2 4102444700' in data
        assert b'1 "5h" 32 300 4102444800 0' in data
    if not cancel:
        assert not Path("/proc", (home/"pid").read_text()).exists()
        calls = (home/"calls").read_text().splitlines()
        assert calls[0] == "initialize"
        assert ("account/rateLimits/read" in calls) == (status in (0,13)), calls


with TemporaryDirectory() as d:
    folder = Path(d)
    for mode, code in (("32",0), ("split",0), ("anon",10), ("apikey",11), ("missing",12), ("error",13),
                       ("invalid",13), ("bad",12), ("flood",12), ("notify",12), ("wait",15)):
        check(folder, mode, code)
    check(folder, "wait", 14, True)
print("quota: read-only RPC, hidden profile, sign-out, timeouts, errors, bounds, cancellation and cleanup")
