"""Exercise startup without opening a desktop, provider, journal or workspace."""
from contextlib import ExitStack
from pathlib import Path
import os
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest.mock import patch

import window
from host import HERE, Workspace


def proof():
    spec = HERE/"src/launch_route.spec.kn"
    source = (HERE/"src/launch_route.kn").read_text().replace("fn launch_route(", "fn main(")
    with TemporaryDirectory() as temp:
        code = Path(temp)/"route.kn"
        command = [os.environ["KERN"], "check", code, "--strict", "--spec", spec]
        code.write_text(source)
        subprocess.run(command, check=True, timeout=15)
        code.write_text(source.replace("8*private", "4*private"))
        bad = subprocess.run(command, capture_output=True, timeout=15)
        assert bad.returncode == 1 and b"E34" in bad.stderr
    print("launch: mode and recovery flags verified, incorrect recovery bit rejected")


def inspect(program):
    def parse(*args):
        return window.launch(args, program)

    def reject(*args):
        p = subprocess.run([program, *args], capture_output=True, timeout=5)
        assert p.returncode == 2 and p.stderr and not p.stdout, (args, p)

    names = sorted(p.name.removesuffix(".boxes.kn") for p in (HERE/"reference").glob("*.boxes.kn"))
    help_text = subprocess.check_output([program, "--help"])
    assert help_text == subprocess.check_output([program, "-h"])
    assert parse().scene == "split-black"
    for name in names:
        assert name.encode() in help_text and parse(name).scene == parse("--", name).scene == name

    snap = parse("--store=work files", "--thread", "+03", "--thread=4", "--thread", "8",
                 "--thread", str(2**63-1))
    assert snap.scene == Workspace(Path("work files").absolute(), (3, 4, 8, 2**63-1))
    assert snap.route == 1
    for option, route in (("--workspace", 3), ("--new-workspace", 6)):
        assert parse(option, "w").route == route
        for slot in range(17):
            args = ["--slot", str(slot)] if slot else []
            plan = parse(option, "w", "--recovery", "r", *args)
            assert (plan.route, plan.slot) == (route+8, slot)
    writable = ["--workspace", "origin", "--recovery", "private path"]
    paths = {"Claude": "/path with spaces", "Grok": "/π=1", "OpenCode": "/a", "Codex": "/b"}
    options = ["--delivery="+k+"="+v for k, v in paths.items()]
    plan = parse(*writable, "--slot=16", "--review-grok", *options, "--limits-codex=/codex",
                 "--diagnose", "73", "--help", "/a b", "11")
    assert plan.route == 11 and plan.scene == Workspace(Path("origin").absolute(), editable=True)
    assert (plan.private, plan.slot, plan.review) == ("private path", 16, True)
    assert plan.enabled == {k: Path(v) for k,v in paths.items()} and plan.codex == "/codex"
    assert plan.facts == ["73", "--help", "/a b", "11"] and not plan.report
    assert parse(*writable, "--diagnose-report=7").report == "7"
    assert parse(*writable, "--limits-snapshot", "snapshot").readings == Path("snapshot")
    assert parse("--work", "one", "--workspace=two").scene.directory == Path("two").absolute()
    assert os.fsencode(parse("--workspace", b"a\xff").scene.directory).endswith(b"/a\xff")
    report = ["--limits-report", "account", "1", "0", "", "file"]
    new = parse("--new-workspace", "new", *(report*32))
    assert new.route == 6 and new.readings.groups == (tuple(report[1:]),)*32
    for bad in (["--slot", "0"], ["--slot", "17"], ["--slot", "-1"], ["--slot=+"],
                ["--slot", "1x"], ["--slot", "9223372036854775808"], ["--thread", "1"],
                ["--limits-snapshot", "s", *report], report[:-1], report*33,
                ["--diagnose-report", "1", "--diagnose", "2"], ["--diagnose"],
                ["--diagnose", "3", "a", "b", "c", "d"], ["--delivery", "Grok=relative"],
                ["--delivery", "Other=/a"], ["--review-grok"], ["--review-grok=0"],
                ["--delivery", "Grok=/a", "--delivery=Grok=/b"], ["--store", "s"], ["chat-light"]):
        reject(*writable, *bad)
    for bad in (["--thread", "0"], ["--thread", str(2**63)], ["--thread", "2", "--thread=02"],
                [f"--thread={n}" for n in range(1, 6)], ["--recovery", "r"], ["--limits-codex", "c"]):
        reject("--store", "s", *bad)
    for bad in (["--new-workspace", "w", "--diagnose", "1"], ["--slot", "1"],
                ["--workspace", "w", "--delivery", "Claude=/a"], ["--work"], ["--limits", "x"],
                ["--thread", "1"], ["--bogus"], ["--store", "--workspace"], ["../workspace"],
                ["--", "--help"], ["chat-black", "chat-light"]):
        reject(*bad)
    print("launch: all samples, pane order, recovery, provider paths, usage sources and crash facts")


def bindings():
    with ExitStack() as stack:
        check = stack.enter_context(patch.object(window, "check_format"))
        session = stack.enter_context(patch.object(window, "Recovery"))
        run = stack.enter_context(patch.object(window, "run", return_value=0))
        timeout = subprocess.TimeoutExpired(["launch", "--workspace", "private-path"], 5)
        with patch.object(window.subprocess, "run", side_effect=timeout):
            try:
                window.main(["--workspace", "private-path"])
            except ValueError as error:
                assert str(error) == "Desktop argument validation timed out."
            else:
                raise AssertionError("accepted a timed out launch")
        run.assert_not_called()
        check.assert_not_called()
        session.assert_not_called()
        assert window.main(["--new-workspace", "new", "--recovery", "private"]) == 0
        session.assert_not_called()
        check.assert_not_called()
        assert callable(run.call_args.kwargs["create"]) and run.call_args.args[1] is None
        assert window.main(["--workspace", "old", "--recovery", "private", "--slot", "3"]) == 0
        scene = Workspace(Path("old").absolute(), editable=True)
        check.assert_called_once_with(scene)
        session.assert_called_once_with(scene, Path("private"), 3, opening=True)
        session.return_value.close.assert_called_once_with()
        assert run.call_args.args[1] == session.return_value and run.call_args.kwargs["create"] is None
        try:
            window.main(["--workspace", "old", "--recovery", "private", "--review-grok"])
        except ValueError:
            pass
        else:
            raise AssertionError("review without delivery")
        assert check.call_count == session.call_count == 1 and run.call_count == 2
    print("launch: existing sessions close, new sessions defer and invalid launches have no side effects")


if __name__ == "__main__":
    if len(sys.argv) == 2:
        inspect(Path(sys.argv[1]))
    else:
        proof()
        inspect(HERE/"build/launch")
        bindings()
