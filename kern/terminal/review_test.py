"""Synthetic Grok requests through the bound watcher and a private PTY."""
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys

import delivery_test as d
from compare import HERE, LEFT, PAGE_DOWN, PAGE_UP, QUIT, TAB
from delivery_test import SEND, paste, rows, wait
from editor_test import BEGIN, END, saved
from preview_test import adapter, text
from pty_test import window
from queue_test import ESC, STOP, prompts

OPEN, DENY, ARM, CONFIRM = b"\x10", b"\x04", b"\x0c", b"\x14"
ASK, TITLE, READY = b"^P Review", b"Grok request   Pane", b"Confirm allow once"
CHILD = HERE.parent / "provider/review_fixture.py"


def scene(root, case):
    return d.fixture(root, "review-" + case, "Grok", folder=case)


def client(store, private, *ids, review=True, preview=False, child=CHILD):
    args = d.args(store, private, *(ids or (61,)), child=child, profile="Grok")
    if preview:
        args.insert(args.index(store), "--preview")
    if review:
        args.insert(args.index(store), "--review-grok")
    return window(d.CLI, *args)


def launch(w, target=ASK):
    w.screen()
    w.screen(b"review"+SEND, marker=b"Sending in")
    return wait(w, target)


def description(screen):
    return "".join((("\n" if y != 2 else "") if s.startswith("| ") else "") + s[2:]
                   for (_, y), (_, s) in screen.items() if s.startswith(("| ", "+ ")))


def escaped(value):
    return "".join("\\\\" if c == "\\" else c if c == "\n" or " " <= c <= "~"
                   else f"\\u{{{ord(c):x}}}" for c in value)


def oracle(case, i=0):
    capture = (CHILD.parent / "reference/review" / (case + ".out")).read_text()
    n, raw = re.findall(r"^permission TICKET (\d+):(.*)\|$", capture, re.M)[i]
    value = re.sub(r"\\(.)", lambda m: "\n" if m[1] == "n" else m[1], raw)
    assert len(value.encode()) == int(n)
    return escaped(value)


def outcome(store, answer):
    assert rows(store, "messages")[-1][2:4] == ("assistant", answer)
    assert len(rows(store, "send_tickets")) == 1


def defaults(root):
    for flags in (["--review-grok"], ["--edit", root, "--review-grok"],
                  ["--edit", root, "--send", "Claude", CHILD, "--review-grok"],
                  ["--edit", root, "--send", "Grok", CHILD, "--review-grok", "--review-grok"]):
        result = subprocess.run([sys.executable, "-I", "-B", d.CLI / "terminal.py", *flags, root],
                                input=b"", capture_output=True, timeout=5)
        assert result.returncode == 64 and not result.stdout
    store, private = scene(root, "deny")
    with client(store, private, review=False, preview=True) as w:
        assert "Review" not in text(launch(w, b"Completed"))
        w.finish(0, QUIT)
    outcome(store, "denied")
    print("terminal review: invalid flags rejected and default delivery denied")


def repeated(root):
    store, private = scene(root, "repeat")
    with client(store, private, preview=True) as w:
        launch(w)
        keys = OPEN+ARM+CONFIRM+DENY
        w.screen(paste(keys), marker=ASK)
        assert saved(private, store)[61][-1] == keys.decode()
        w.screen(b""+"keep 猫".encode()+LEFT, marker=b"keep")
        combined = w.screen(OPEN+ARM+CONFIRM, marker=ASK)
        assert "Untrusted" not in text(combined)
        first = w.screen(OPEN, marker=TITLE)
        assert description(first) == oracle("repeat") and "Thread 61" in text(first)
        for keys in (b"yYnN\r", CONFIRM, ARM+CONFIRM, paste(ARM+CONFIRM+DENY+STOP+QUIT),
                     b"\x1b[1;5Y", b"\x1b[1;5N"):
            assert READY.decode() not in text(w.screen(keys, marker=TITLE))
        w.screen(ARM, marker=READY)
        w.screen(CONFIRM, marker=b"Allow once pending")
        w.screen(b"x", marker=TITLE)
        w.screen(ARM, marker=READY)
        w.screen(BEGIN[:3], marker=TITLE)
        w.screen(BEGIN[3:]+ARM+CONFIRM+END, marker=TITLE)
        assert READY.decode() not in text(w.screen(CONFIRM, marker=TITLE))
        w.screen(ESC, marker=ASK)
        w.screen(OPEN, marker=TITLE)
        w.screen(ARM, marker=READY)
        w.screen(CONFIRM, marker=b"Decision sent")
        wait(w, ASK)
        assert "Untrusted" not in text(w.screen(CONFIRM, marker=ASK))
        second = w.screen(OPEN, marker=TITLE)
        assert description(second) == oracle("repeat", 1)
        w.screen(CONFIRM, marker=TITLE)
        w.screen(DENY, marker=b"Decision sent")
        wait(w, b"Completed")
        w.finish(0, QUIT)
    outcome(store, "denied")
    assert saved(private, store)[61][-3:] == (5, 5, "keep 猫")
    for file in [*private.glob("*.ktb"), store / "log.ktl"]:
        assert b"Read 1" not in file.read_bytes() and b"Read 2" not in file.read_bytes()
    print("terminal review: two Rust descriptions, one allow, one denial, inert paste and fresh intent")


def maximum(root):
    store, private = scene(root, "limit")
    with client(store, private) as w:
        launch(w)
        w.screen(OPEN, marker=TITLE)
        w.screen(resize=(5, 30), marker=b"Resize")
        w.screen(ARM, marker=b"Resize")
        w.screen(CONFIRM, marker=b"Resize")
        w.screen(resize=(10, 60), marker=b"Read to the end")
        w.screen(ARM, marker=b"Read to the end")
        w.screen(CONFIRM, marker=b"Read to the end")
        top = w.screen(resize=(20, 160), marker=b"Read to the end")
        w.screen(PAGE_DOWN, marker=b"Rows 17")
        assert description(w.screen(PAGE_UP, marker=b"Rows 1 ")) == description(top)
        body = description(top)
        for _ in range(8):
            screen = w.screen(PAGE_DOWN, marker=b"PgUp")
            body += description(screen)
            if "^L Allow once" in text(screen):
                break
        assert body == oracle("limit")
        w.screen(ARM, marker=READY)
        w.screen(CONFIRM, marker=b"Decision sent")
        wait(w, b"Completed")
        w.finish(0, QUIT)
    outcome(store, "allowed")
    print("terminal review: full 8192-byte Rust description, resize, scrolling and final page gate")


def changing(root):
    store, private = scene(root, "wrong")
    # The shared child holds a cleanup sentinel for the whole turn.
    # Separate those files so two readers in this same project can overlap.
    child = root / "concurrent"
    source = CHILD.read_text()
    assert source.count('open("live-group",') == 1
    child.write_text(source.replace('open("live-group",', 'open(f"live-{os.getpid()}",'))
    child.chmod(0o700)
    with client(store, private, 61, 62, child=child) as w:
        w.screen()
        w.screen(b"review"+SEND+TAB+b"review"+SEND, marker=b"Sending in")
        for _ in range(30):
            screen = wait(w, ASK)
            if "^P Review" in screen[60, 0][1] and "^P Review" in screen[0, 0][1]:
                break
        else:
            raise AssertionError("both offers must be live before switching panes")
        assert "Pane 1   Thread 61" in text(w.screen(OPEN, marker=TITLE))
        w.screen(ARM, marker=READY)
        w.screen(TAB, marker=ASK)
        w.screen(CONFIRM, marker=ASK)
        assert "Pane 2   Thread 62" in text(w.screen(OPEN, marker=TITLE))
        w.screen(CONFIRM, marker=TITLE)
        w.screen(DENY, marker=b"Decision sent")
        w.screen(TAB, marker=ASK)
        w.screen(OPEN, marker=TITLE)
        w.screen(CONFIRM, marker=TITLE)
        w.screen(DENY, marker=b"Decision sent")
        for _ in range(20):
            result = wait(w, b"Completed")
            if all("Completed" in result[x, 0][1] for x in (0, 60)):
                break
        w.finish(0, QUIT)
    assert sorted((r[1], r[3]) for r in rows(store, "messages")
                  if r[1] in (61, 62) and r[2] == "assistant") == [(61, "denied"), (62, "denied")]
    print("terminal review: two concurrent identical offers, pane switch disarmed both choices")



def spoof(root):
    store, private = scene(root, "spoof")
    with client(store, private, preview=True) as w:
        initial = launch(w, b"forged")
        assert "^P Review" not in text(initial)
        assert "Untrusted" not in text(w.screen(OPEN, marker=b"forged"))
        (root / "spoof/ready").touch()
        wait(w, ASK)
        screen = w.screen(OPEN, marker=TITLE)
        assert description(screen) == oracle("deny")
        w.screen(DENY, marker=b"Decision sent")
        wait(w, b"Completed")
        w.finish(0, QUIT)
    outcome(store, "denied")

    # Inject untrusted characters into a disposable copy of the offline child.
    store, private = scene(root, "title")
    body = 'Confirm allow once\n\x1b[2J\x1b]52;c;AAA\x07\r\x9b\u202e\u2066\ufeff\\π😀\x10\x0c\x14'
    child = root / "hostile"
    source = CHILD.read_text()
    assert source.count('title=f"Read {index}"') == 1
    child.write_text(source.replace('title=f"Read {index}"', 'title=' + repr(body)))
    child.chmod(0o700)
    with client(store, private, child=child) as w:
        launch(w)
        screen = w.screen(OPEN, marker=TITLE)
        assert description(screen) == escaped("Grok · " + body + " ")
        assert screen[0, 21][1].startswith("^D Deny")
        w.screen(CONFIRM, marker=TITLE)
        w.screen(DENY, marker=b"Decision sent")
        wait(w, b"Completed")
        w.finish(0, QUIT)
    outcome(store, "denied")
    print("terminal review: forged preview, hostile controls, Unicode and untrusted choices stayed inert")


def refusals(root):
    for case in ("expire", "blocked", "stale"):
        store, private = scene(root, case)
        with adapter(f"""
from unittest.mock import patch
original = wire.Watch
class Timed(original):
    def __init__(self, *args, **kwargs):
        kwargs['review_ms'] = 1500
        super().__init__(*args, **kwargs)
        if {case!r} == 'blocked':
            decide = self.reviews.decide
            def blocked(*args):
                flag = Path('attempted')
                assert not flag.exists()
                flag.touch()
                with patch('delivery_review.os.write', side_effect=BlockingIOError):
                    return decide(*args)
            self.reviews.decide = blocked
wire.Watch = Timed
if {case!r} == "stale":
    answer = Transport.answer
    def changed(self, pane, index, data, decision):
        from dataclasses import replace
        assert answer(self, pane, index, data, "Y") == "stale"
        assert answer(self, pane, index+1, data, decision) == "stale"
        assert answer(self, replace(pane, slot=2), index, data, decision) == "stale"
        assert answer(self, replace(pane, thread=62), index, data, decision) == "stale"
        assert answer(self, pane, index, data[:64]+b"z"*32+data[96:], decision) == "stale"
        assert answer(self, pane, index, data[:96]+b"z"*32+data[128:], decision) == "stale"
        assert answer(self, replace(pane, token=pane.token+1), index, data, decision) == "stale"
        watch = self.watches[self.thread]
        watch.reviews.request = replace(watch.reviews.request)
        return answer(self, pane, index, data, decision)
    Transport.answer = changed
"""):
            with client(store, private) as w:
                launch(w)
                w.screen(OPEN, marker=TITLE)
                w.screen(ARM, marker=READY)
                if case != "expire":
                    w.screen(CONFIRM, marker=b"No retry")
                    w.screen(CONFIRM)
                result = wait(w, b"Completed")
                assert "Untrusted" not in text(result)
                w.screen(CONFIRM)
                w.finish(0, QUIT)
        outcome(store, "denied")
    assert (d.CLI / "attempted").is_file()
    print("terminal review: armed expiry, blocked single write, stale pane, ticket, token and copied request")


def followup(root):
    # Keep the same offer on consecutive turns. Require a fresh choice
    # on the second and validate that the queued prompt carried history.
    store, private = scene(root, "chain")
    child = root / "chained"
    source = CHILD.read_text()
    line, = [s for s in source.splitlines() if s.startswith('assert call("session/prompt"')]
    child.write_text(source.replace(line, """
request = call("session/prompt", 3)
prompt = request["prompt"][0]["text"]
assert request == dict(sessionId=SESSION, prompt=[dict(type="text", text=prompt)])
if prompt == "review":
    CASE = "allow"
else:
    assert "allowed" in prompt and prompt.endswith("Current request:\\nnext")
    CASE = "deny"
"""))
    child.chmod(0o700)
    with client(store, private, child=child, preview=True) as w:
        launch(w)
        w.screen(b"next"+SEND+b"newer", marker=b"Queued 1/1")
        first = w.screen(OPEN, marker=TITLE)
        w.screen(ARM, marker=READY)
        w.screen(CONFIRM, marker=b"Decision sent")
        wait(w, b"Sending soon")
        wait(w, ASK)
        w.screen(CONFIRM, marker=ASK)
        second = w.screen(OPEN, marker=TITLE)
        assert description(first) == description(second) == oracle("allow")
        w.screen(CONFIRM, marker=TITLE)
        w.screen(DENY, marker=b"Decision sent")
        wait(w, b"Completed")
        w.finish(0, QUIT)
    assert [r[3] for r in rows(store, "messages") if r[1] == 61] == [
        "review", "allowed", "next", "denied"]
    assert saved(private, store)[61][-1] == "newer" and not prompts(private)
    print("terminal review: identical follow-up needed a new decision and preserved newer typing")


def replacement(root):
    # Force an offer replacement on the last poll before answering. Even
    # an identical description must be re-opened with the new binding.
    store, private = scene(root, "changed")
    with adapter("""
offer = Transport.offer
def replace_ticket(self, pane):
    data, seconds = offer(self, pane)
    if data and Path("replace").exists():
        return data[:96] + b"0"*32 + data[128:], seconds
    return data, seconds
Transport.offer = replace_ticket
def forbidden(*args):
    raise AssertionError("stale choice reached the adapter")
Transport.answer = forbidden
"""):
        with client(store, private) as w:
            launch(w)
            w.screen(OPEN, marker=TITLE)
            w.screen(ARM, marker=READY)
            w.screen(CONFIRM, marker=b"Allow once pending")
            (d.CLI / "replace").touch()
            result = wait(w, ASK)
            assert "Untrusted" not in text(result)
            w.screen(CONFIRM, marker=ASK)
            w.screen(STOP, marker=b"Stopp")
            w.finish(0, QUIT)
    assert not any(r[2] == "assistant" and r[1] == 61 for r in rows(store, "messages"))
    print("terminal review: replacement on the last poll revoked the pending allow")


def stopping(root):
    for case in ("stop", "timeout"):
        store, private = scene(root, case)
        with client(store, private) as w:
            launch(w)
            w.screen(b"later"+SEND+b"private", marker=b"Queued 1/1")
            w.screen(OPEN, marker=TITLE)
            w.screen(ARM, marker=READY)
            w.screen(CONFIRM, marker=b"Allow once pending")
            if case == "stop":
                result = w.screen(STOP, marker=b"Stopp")
                if "Stopped" not in text(result):
                    wait(w, b"Stopped")
                w.finish(0, QUIT)
            else:
                w.finish(128+signal.SIGTERM, sig=signal.SIGTERM)
        assert not (root / case / "unexpected-reply").exists()
        with client(store, private) as w:
            result = w.screen(marker=b"Paused 1/1")
            assert "private" in text(result) and "^P Review" not in text(result)
            w.screen(OPEN+ARM+CONFIRM, marker=b"Paused 1/1")
            w.finish(0, QUIT)
        assert prompts(private) == ["later"] and len(rows(store, "send_tickets")) == 1
    print("terminal review: Stop and SIGTERM before write, restored paused queue without consent")


if __name__ == "__main__":
    work = Path(sys.argv[1]).absolute()
    root = work / "reviews"
    root.mkdir()
    d.BIN = work / ".build"
    d.CLI = root / "host/terminal"
    d.CLI.mkdir(parents=True)
    (d.CLI.parent / "desktop").symlink_to(HERE.parent / "desktop")
    (d.CLI / ".build").symlink_to(d.BIN)
    for name in ("terminal.py", "transport.py"):
        shutil.copyfile(HERE / name, d.CLI / name)
    failures = []
    for case in (defaults, repeated, maximum, changing, spoof, refusals, followup, replacement, stopping):
        if len(sys.argv) > 2 and case.__name__ not in sys.argv[2:]:
            continue
        try:
            case(root)
        except Exception as error:
            error.add_note(case.__name__)
            failures.append(error)
    if failures:
        raise ExceptionGroup("terminal review failures", failures)
