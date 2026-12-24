"""Explicit Linux integration check. Only disposable user units and synthetic data."""
from configparser import ConfigParser
from pathlib import Path
import subprocess
import tempfile
from uuid import uuid4

from cases import HERE, WORK
from format_test import LAYOUT, NEWER, bound_pair, replaced, resume, tree
from schema_cases import future_files, renamed, retyped


def restart_policy():
    policies = []
    for name in ("alerts", "upstream"):
        folder = "omarchy/maintenance" if name == "upstream" else "omarchy"
        unit = HERE.parents[1] / folder / f"pbraincode-{name}.service"
        cfg = ConfigParser(interpolation=None)
        cfg.read_string(unit.read_text())
        section = cfg["Service"]
        policies.append((section["Restart"], section["RestartPreventExitStatus"]))
    assert policies == [("on-failure", "78")]*2
    return policies[0]


def supervise(h, control, diagnostic=NEWER):
    # Use the two product policies on the actual native exchange. Limit
    # even an unexpected retry loop to two starts in this disposable unit.
    restart, prevent = restart_policy()
    name = "p3-sync-format-" + uuid4().hex + ".service"
    log = h.root.parent / (name + ".err")
    output = log.with_suffix(".out")
    properties = [
        "Type=exec", f"Restart={restart}", "RestartSec=100ms",
        "StartLimitIntervalSec=60s", "StartLimitBurst=2",
        "Nice=15", "CPUWeight=10", "CPUQuota=100%", "MemoryMax=512M",
        "MemorySwapMax=0", "UMask=0077", "NoNewPrivileges=yes",
        f"StandardError=append:{log}", f"StandardOutput=append:{output}",
    ]
    if not control:
        properties.append(f"RestartPreventExitStatus={prevent}")
    args = ["systemd-run", "--user", "--quiet", "--wait", "--unit="+name]
    args.extend("--property="+prop for prop in properties)
    before = tree(h.root, h.p.a, h.p.b)
    ctl = ["systemctl", "--user"]
    try:
        run = subprocess.run([*args, *h.command(h.args())], capture_output=True, timeout=10)
        assert run.returncode != 0 and log.exists(), run
        fields = "ActiveState,Result,ExecMainStatus,NRestarts"
        query = subprocess.run([*ctl, "show", name, "--property="+fields], text=True,
                               capture_output=True, check=True, timeout=4)
        state = dict(line.split("=",1) for line in query.stdout.splitlines())
        assert state["ActiveState"] == "failed" and state["ExecMainStatus"] == "78", state
        if control:
            assert state["Result"] == "start-limit-hit" and int(state["NRestarts"]) >= 1, state
        else:
            assert state["Result"] == "exit-code" and state["NRestarts"] == "0", state
        assert log.read_bytes() == diagnostic * (2 if control else 1)
        assert not output.read_bytes() and tree(h.root, h.p.a, h.p.b) == before
        print("control" if control else "protected", state, "diagnostics", 2 if control else 1)
    finally:
        for action in ("stop", "reset-failed"):
            subprocess.run([*ctl, action, name], capture_output=True, timeout=4)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=WORK) as folder:
        host = bound_pair(Path(folder))
        with replaced(host.p.b / "reply_usage.ktb", b"KTB2"):
            supervise(host, False)
            supervise(host, True)
        usage = host.p.b / "reply_usage.ktb"
        with replaced(usage, renamed(usage.read_bytes())):
            supervise(host, False, LAYOUT)
        with replaced(usage, retyped(usage.read_bytes())):
            supervise(host, False, LAYOUT)
        with replaced(host.record, retyped(host.record.read_bytes(), value=0.25)):
            supervise(host, False, LAYOUT)
        changes = list(future_files(host.p.b))
        for target, data in (changes[0], changes[-1]):
            with replaced(target, data):
                supervise(host, False, LAYOUT)
        resume(host)
        print("service: restored compatible files and completed the pending exchange")
