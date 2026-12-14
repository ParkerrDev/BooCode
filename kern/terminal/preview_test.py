"""Bound previews through compiled tools on disposable PTYs only."""
from contextlib import contextmanager
from pathlib import Path
import shutil
import signal
import sys

import delivery_test as d
from compare import END, HERE, HOME, LEFT, ORACLE, PAGE_UP, QUIT, TAB
from delivery_test import SEND, fixture, rows, wait
from editor_test import ALL, saved
from forms.storage import decode
from pty_test import window
from queue_test import EDIT, STOP, prompts

CLIENT = HERE / "preview_child.py"
RELOAD = b"\x12"


def client(store, private, *ids, preview=True):
    args = d.args(store, private, *(ids or (61,)), child=CLIENT)
    if preview:
        args.insert(args.index(store), "--preview")
    return window(d.CLI, *args)


def step(store, case, stage="go"):
    (store.with_name(store.name + "-project") / f"{case}-{stage}").touch()


def text(screen, x=0):
    return "\n".join(s for (column, _), (_, s) in screen.items() if column == x)


def absent(private, *strings):
    for image in private.glob("*.ktb"):
        # "waiting" is both a synthetic preview and a send column name.
        for row in decode(image.read_bytes()).rows:
            for value in row:
                if isinstance(value, str):
                    assert all(s not in value for s in strings), image.name
                elif isinstance(value, bytes):
                    assert all(s.encode() not in value for s in strings), image.name


def launch(w, case):
    w.screen()
    w.screen(case.encode()+SEND, marker=b"Sending in")
    return wait(w, b"Accepted")


def reference(root):
    store, private = fixture(root, "preview-layout")
    with client(store, private) as w:
        launch(w, "scene")
        step(store, "scene")
        assert "secret thinking" not in text(wait(w, b"seventh"))
        cases = (ORACLE / "preview.out").read_text().split("@ ")[1:]
        for case in cases:
            header, *expected = case.splitlines()
            width, height, op = header.split()
            h = int(height)
            if op == "grow":
                step(store, "scene", "grow")
                # A new prefix must leave the scrolled passage in place.
                wait(w, b"first")
                result = wait(w, b"first")
            elif op in ("up", "end", "home"):
                result = w.screen({"up": PAGE_UP, "end": END, "home": HOME}[op], marker=b" Slot")
            else:
                result = w.screen(resize=(h+3, int(width)+1), marker=b" Slot")
            lines = [s for (_, y), (_, s) in result.items() if 1 <= y <= h]
            assert lines == [s[1:-1] for s in expected], (header, lines, expected)
        w.screen(END, resize=(22, 120), marker=b"tail")
        step(store, "scene", "end")
        result = wait(w, b"Completed")
        assert "assistant   saved scene" in text(result) and "seventh" not in text(result)
        w.finish(0, QUIT)
    absent(private, "seventh", "secret thinking")
    print(f"terminal preview: {len(cases)} Rust views, fragmented UTF-8, 8 columns, scroll and final refresh")


def siblings(root):
    store, private = fixture(root, "preview-both")
    with client(store, private, 61, 62) as w:
        w.screen()
        w.screen(b"right"+SEND+TAB+b"left"+SEND, marker=b"Sending in")
        wait(w, b"Accepted")
        for name in ("right", "left"):
            step(store, name)
        screen = wait(w, b"live-left")
        if "live-right" not in text(screen, 60):
            screen = wait(w, b"live-right")
        for x, name, other in ((0, "left", "right"), (60, "right", "left")):
            assert f"live-{name}]52;c;X[2J!" in text(screen, x)
            assert "live-" + other not in text(screen, x)
        w.screen(b"queued"+SEND+"new 猫".encode()+LEFT+EDIT+ALL+b"second", marker=b"Save edit")
        step(store, "left", "grow")
        assert "second" in text(wait(w, b"extra-left"))
        w.screen(SEND, marker=b"Paused 1/1")
        assert saved(private, store)[61][-3:] == (4, 4, "new 猫")
        w.screen(d.STOP, marker=b"Queued 1/1")
        step(store, "right", "grow")
        assert "extra-left" in text(wait(w, b"extra-right"))
        assert "extra-right" in text(w.screen(RELOAD, marker=b"Reloaded"), 60)
        absent(private, "live-", "extra-")
        step(store, "left", "end")
        held = wait(w, b"Sending soon")
        assert "saved left" in text(held) and "live-left" not in text(held)
        assert "live-right" in text(held, 60)
        stop = w.screen(TAB+STOP, marker=b"Stopp")
        assert "live-right" not in text(stop, 60)
        if "Stopped" not in text(stop, 60):
            wait(w, b"Stopped")
        w.screen(TAB+b"!", marker=b"new !")
        for _ in range(32):
            ready = wait(w, b"new !")
            assert "live-left" not in text(ready)
            if "Accepted" in text(ready):
                break
        else:
            raise AssertionError("follow-up did not reach acceptance")
        step(store, "second")
        result = wait(w, b"live-second")
        assert "live-left" not in text(result) and "live-right" not in text(result, 60)
        assert "saved left" in text(result) and "new !" in text(result)
        step(store, "second", "end")
        final = wait(w, b"Completed")
        assert "saved second" in text(final) and "live-second" not in text(final)
        w.finish(0, QUIT)
    assert saved(private, store)[61][-1] == "new !猫" and not prompts(private)
    assert len(rows(store, "send_tickets")) == 3
    assert all("live-" not in r[3] for r in rows(store, "messages"))
    absent(private, "live-", "extra-")
    print("terminal preview: concurrent panes, safe controls, reload, amendment, Stop and queued replacement")


def failure(root):
    store, private = fixture(root, "preview-failed")
    with client(store, private) as w:
        launch(w, "bad")
        step(store, "bad")
        wait(w, b"live-bad")
        w.screen(b"later"+SEND+b"typing", marker=b"Queued 1/1")
        w.screen(EDIT+b" amended", marker=b"Save edit")
        step(store, "bad", "end")
        result = wait(w, b"Failed")
        assert "live-bad" not in text(result) and "later amended" in text(result)
        assert "typing" in text(w.screen(SEND, marker=b"Paused 1/1"))
        w.finish(0, QUIT)
    with client(store, private) as w:
        result = w.screen(marker=b"Paused 1/1")
        assert "typing" in text(result) and "live-bad" not in text(result)
        w.finish(0, QUIT)
    assert rows(store, "messages")[-1][2] == "error" and prompts(private) == ["later amended"]
    absent(private, "live-bad")
    print("terminal preview: provider failure, saved error, newer typing and paused recovery")


@contextmanager
def adapter(extra):
    # Inject transport faults into this fixture's copy only.
    module = d.CLI / "transport.py"
    original = module.read_text()
    module.write_text(original + "\n" + extra)
    try:
        yield
    finally:
        module.write_text(original)


def readers(root):
    for mode in ("closed", "slow", "off", "wrong"):
        store, private = fixture(root, "reader-" + mode)
        with adapter(f"""
import fcntl
class Reader(wire.Watch):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, **kwargs)
        mode = {mode!r}
        if mode == 'off':
            assert self.preview.reader is None and self.task.args[-1] == 'bound'
            return
        assert self.preview.reader is not None
        if mode == 'closed':
            self.preview.close()
        if mode == 'slow':
            assert fcntl.fcntl(self.preview.reader, fcntl.F_SETPIPE_SZ, 8192) == 8192
            self.preview.read = lambda turn: None
        if mode == 'wrong':
            read = self.preview.read
            def wrong(turn):
                other = ('a' if turn[0] != 'a' else 'b') + turn[1:]
                result = read(other)
                if self.preview.reader is None:
                    (Path(args[0]).parent / 'mismatch').touch()
                return result
            self.preview.read = wrong
wire.Watch = Reader
"""):
            with client(store, private, preview=mode != "off") as w:
                launch(w, mode)
                step(store, mode)
                if mode == "wrong":
                    for _ in range(20):
                        result = wait(w, b"Accepted")
                        assert "live-wrong" not in text(result)
                        if (root / "mismatch").exists():
                            break
                    else:
                        raise AssertionError("misbound preview pipe remained open")
                step(store, mode, "end")
                result = wait(w, b"Completed")
                assert "saved " + mode in text(result)
                w.finish(0, QUIT)
        assert rows(store, "messages")[-1][2:4] == ("assistant", "saved " + mode)
        assert len(rows(store, "send_tickets")) == 1
    print("terminal preview: closed, saturated, disabled and wrong-turn readers preserved completion")


def disputed(root):
    # Withhold the proof altogether. Reading the stream before the store
    # and the durable controller agree would fail the test immediately.
    store, private = fixture(root, "preview-disputed")
    step(store, "wrong")
    with adapter("""
def unresolved(self, pane, watch):
    watch.preview.read = lambda *_: sys.exit(9)
    return "uncertain"
Transport.resolve = unresolved
"""):
        with client(store, private) as w:
            w.screen()
            w.screen(b"wrong"+SEND, marker=b"Sending in")
            result = wait(w, b"Unconfirmed")
            assert "live-wrong" not in text(result)
            w.finish(0, QUIT)
    with client(store, private) as w:
        w.screen(marker=b"Unconfirmed")
        result = w.screen(d.CHECK, marker=b"Accepted, check history")
        assert "live-wrong" not in text(result)
        w.finish(0, QUIT)
    assert len(rows(store, "send_tickets")) == 1

    # A consistent but foreign digest on the renderer pipe must also
    # fail the independent check against the locked ticket table.
    store, private = fixture(root, "preview-digest")
    with adapter("""
read_live = Transport.live
def changed(self, pane, result):
    packet = read_live(self, pane, result)
    if len(packet) < 96:
        return packet
    if len(packet) > 96:
        (self.store.parent / "foreign-digest").touch()
    return (b"0" if packet[:1] != b"0" else b"1") + packet[1:]
Transport.live = changed
"""):
        with client(store, private) as w:
            launch(w, "wrong")
            step(store, "wrong")
            for _ in range(20):
                result = wait(w, b"Accepted")
                assert "live-wrong" not in text(result)
                if (root / "foreign-digest").exists():
                    break
            else:
                raise AssertionError("no synthetic digest mismatch")
            assert "live-wrong" not in text(w.screen(RELOAD, marker=b"Reloaded"))
            step(store, "wrong", "end")
            assert "saved wrong" in text(wait(w, b"Completed"))
            w.finish(0, QUIT)
    print("terminal preview: no read before settlement, foreign ticket digest refused by Kern")


def late(root):
    store, private = fixture(root, "late-reader")
    # Hold the final callback and a late suffix until after Ctrl+R sees
    # the final row. Neither the old prefix nor its growth may reappear.
    with adapter("""
original = Transport.live
def delayed(self, pane, result):
    flag = self.store.parent / "release-callback"
    if result == "waiting" and self.thread in self.confirmed and hasattr(self, "old"):
        return self.old + b"-too-late" if (self.store.parent / "release-prefix").exists() else b""
    data = original(self, pane, result)
    if len(data) > 96:
        self.old = data
        watch = self.watches[self.thread]
        poll = watch.poll
        watch.poll = lambda: poll() if flag.exists() else "waiting"
    return data
Transport.live = delayed
"""):
        with client(store, private) as w:
            launch(w, "late")
            step(store, "late")
            wait(w, b"live-late")
            step(store, "late", "end")
            for _ in range(30):
                if not rows(store, "live_turns"):
                    break
                wait(w, b"Accepted")
            else:
                raise AssertionError("missing terminal transaction")
            result = w.screen(RELOAD, marker=b"Reloaded")
            assert "saved late" in text(result) and "live-late" not in text(result)
            (root / "release-prefix").touch()
            for _ in range(2):
                result = wait(w, b"saved late")
                assert "live-late" not in text(result) and "too-late" not in text(result)
            (root / "release-callback").touch()
            wait(w, b"Completed")
            w.finish(0, QUIT)
    print("terminal preview: final row superseded a delayed callback and late prefix")


def restart(root):
    store, private = fixture(root, "preview-restart")
    with client(store, private) as w:
        launch(w, "right")
        step(store, "right")
        wait(w, b"live-right")
        w.screen(b"follow"+SEND+b"keep", marker=b"Queued 1/1")
        w.finish(128+signal.SIGTERM, sig=signal.SIGTERM)
    with client(store, private) as w:
        result = w.screen(marker=b"Paused 1/1")
        assert "live-right" not in text(result) and "keep" in text(result)
        w.finish(0, QUIT)
    assert prompts(private) == ["follow"] and len(rows(store, "send_tickets")) == 1
    absent(private, "live-right")
    print("terminal preview: interrupted accepted turn reopened without prefix or automatic follow-up")


if __name__ == "__main__":
    root = Path(sys.argv[1]).absolute()
    d.BIN = root / ".build"
    d.CLI = root / "stream/terminal"
    d.CLI.mkdir(parents=True)
    (d.CLI.parent / "desktop").symlink_to(HERE.parent / "desktop")
    (d.CLI / ".build").symlink_to(d.BIN)
    for name in ("terminal.py", "transport.py"):
        shutil.copyfile(HERE / name, d.CLI / name)
    failures = []
    for case in (reference, siblings, failure, readers, disputed, late, restart):
        try:
            case(root)
        except Exception as error:
            error.add_note(case.__name__)
            failures.append(error)
    if failures:
        raise ExceptionGroup("terminal preview failures", failures)
