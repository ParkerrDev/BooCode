"""Replay key presses without loading GTK or opening a window."""
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from host import DOCUMENT_ACTIONS, HERE, IME_EVENT, KEY_EVENT, connect, deferred_text, keyboard_router, keyboard_signal

ENTER, ESCAPE, LEFT, UP, PAGE_DOWN = 65293, 65307, 65361, 65362, 65366


def fields(key, *, shift=False, control=0, page=0, active=1, busy=False, saving=False,
           outbox=False, captured=False, held=False, editable=True, reviews=False, pending=0):
    printable = isinstance(key, str)
    symbol, lower = (ord(key), ord(key.lower())) if printable else (key, key)
    return (symbol, lower, shift, control, page, active, busy, saving, outbox, captured,
            held, editable, reviews, printable, pending)


def isolated(route, key, **state):
    result = route(*fields(key, **state))
    if result[0] == 16:
        deferred_text(route, [(None, fields(key)[0])], int)
    return result


def shortcuts(route):
    def expect(result, key, **state):
        actual = tuple(isolated(route, key, **state))
        assert actual == result, (key, state, actual, result)

    assert route(*fields(65315))[3] == 6
    for state in (dict(shift=True), dict(control=1), dict(page=2), dict(editable=False), dict(busy=True)):
        assert isolated(route, 65315, **state)[3] != 6

    for key, action in zip("twnromspuhil1234", (1, 3, 4, 7, 79, 50, 13, 14, 85, 72, 73, 76, 8, 9, 10, 11)):
        expect((2, action, 0, 1), key, control=1)
    for key, action in (("J", 66), (UP, 67), ("E", 70), ("F", 60), ("R", 71), ("t", 2)):
        expect((2, action, 0, 1), key, control=1, shift=True, outbox=True)
    expect((0, 0, 0, 1), "t", control=1, editable=False)
    expect((0, 0, 0, 1), "t", control=2)
    expect((8, 0, 0, 1), "x", control=1, held=True)
    expect((9, 0, 0, 1), "x", control=1)
    expect((0, 0, 0, 1), "v", control=1, held=True)
    expect((12, 0, 0, 1), "g", control=1, reviews=True)
    expect((13, 0, 0, 0), ESCAPE, captured=True)
    expect((14, 0, 0, 2), ENTER, outbox=True)
    expect((15, 0, 0, 3), ESCAPE, outbox=True)
    expect((17, 0, 0, 0), "j", busy=True, control=1, outbox=True)
    expect((18, 0, 0, 0), ENTER, busy=True, page=2)
    expect((5, 12, 0, 1), "雪", busy=True, saving=True)
    expect((7, 11, 2, 1), "a", busy=True, saving=True, control=1)
    expect((16, 0, 0, 0), ESCAPE, busy=True, saving=True)
    expect((4, 0, 11, 1), LEFT, control=1, shift=True)
    expect((6, 11, 3, 5), "Z", control=1, shift=True)
    expect((2, 18, 0, 2), ENTER, page=1)
    expect((2, 61, 0, 1), UP, page=2)
    expect((3, 15, 1, 2), ENTER, page=3)
    expect((3, 29, 2, 2), ENTER, page=4)
    expect((3, 29, 1, 1), 65056, page=4, active=2)
    expect((2, 50, 0, 1), "q", control=1, page=5)
    expect((1, 0, 0, 1), "x", control=1, page=6)
    expect((2, 73, 0, 1), "i", control=1, page=7)
    expect((11, 0, 0, 1), "q", control=1, page=8)
    expect((2, 85, 0, 1), "u", control=1, page=9)
    expect((3, 75, 2, 0), PAGE_DOWN, page=10)
    expect((1, 0, 0, 0), PAGE_DOWN, page=10, busy=True)


def editing(route):
    with connect("split-black") as window:
        def press(key, **state):
            op, code, mods, _ = route(*fields(key, active=window.active, **state))
            assert 3 <= op <= 7
            value = {5: key, 6: "z", 7: "a"}.get(op, "")
            window.send(code, mods, 0, 0, value)

        press("a", control=1)
        press("雪")
        press("é")
        press(LEFT, shift=True)
        assert window.selection() == "é"
        press("q")
        assert window.record()[1] == "雪q".encode()
        press("z", control=1)
        assert window.record()[1] == "雪é".encode()
        press("Z", control=1, shift=True)
        assert window.record()[1] == "雪q".encode()


def search_fixture(folder):
    path = Path(folder) / "search.kn"
    source = (HERE / "reference/draft-black.kn").read_text().split("table messages {")[0]
    path.write_text(source + """table messages {
  thread id role body
}
table search {
  limit query
  30 ""
}
table results {
  id pane project name title provider status
}
""")
    return path


def clipboard():
    with connect("split-black") as w:
        w.send(11, 2, value="a")
        old = w.tree
        assert w.paste(old, "a\tb\r\nc\u2028d\r🙂") == "inserted"
        assert w.record()[1] == "a\tb\nc\u2028d\r🙂".encode()
        assert w.paste(old, "stale") == "changed"
        w.send(11, 2, value="z")
        assert w.selection() == "Keep this draft."
        frame = w.tree
        for text, status in (("", "empty"), ("x\0y", "limit"), ("x"*131073, "limit")):
            assert w.paste(frame, text) == status
            assert w.tree is frame and w.selection() == "Keep this draft."
        assert w.paste(frame, "a🙂béc") == "inserted"
        w.send(0)
        w.send(0, 1)
        assert w.anchor > w.focus and w.selection(cut=True) == w.selection() == "é"
        assert w.record()[1] == "a🙂béc".encode()
        w.send(6)
        assert w.record()[1] == "a🙂bc".encode()
        w.send(11, 2, value="z")
        assert w.selection() == "é"
        w.send(11, 2, value="a")
        assert w.paste(w.tree, "\r\n"*65536) == "inserted"
        assert w.record()[1] == b"\n"*65536

    with TemporaryDirectory() as folder, connect(search_fixture(folder)) as w:
        assert w.paste(w.tree, "a\tb\r\nc\u2028d\u2029") == "inserted"
        assert w.record()[1] == b"a\tbcd"
        w.send(11, 2, value="a")
        assert w.paste(w.tree, "\r\n\u2028\u2029") == "empty"
        assert w.selection() == "a\tbcd"
        assert w.paste(w.tree, "é"*256+"\r\n") == "inserted"
        assert w.paste(w.tree, "z") == "limit"
        assert w.record()[1] == ("é"*256).encode()


def document_keys(route):
    def press(key, *, targets=True, focused=True, help_visible=False, marked=False, **state):
        result = route(*fields(key, **state), targets=targets, focused=focused,
                       help_visible=help_visible, marked=marked)
        if result[0] == 16:
            deferred_text(route, [(None, fields(key)[0])], int)
        return tuple(result)

    assert press(ESCAPE, help_visible=True) == (21, 0, 0, 0)
    assert press(ESCAPE, help_visible=True, busy=True)[0] == 16
    assert press(ESCAPE, captured=True)[0] == 13
    assert press(ENTER, outbox=True) == (20, 6, 0, 0)
    assert press(65421) == (20, 6, 0, 0)
    assert press(ENTER, focused=False, outbox=True)[0] == 14
    assert press(ENTER, marked=True, outbox=True)[3] == 2
    assert press(65289, shift=True) == (20, 4, 0, 1)
    assert press(65056) == (20, 4, 0, 1)
    for state in (dict(control=1), dict(control=2), dict(page=2), dict(busy=True),
                  dict(captured=True), dict(marked=True), dict(targets=False)):
        assert press(65289, **state)[0] != 20
        assert press(" ", **state)[0] != 20
    assert press(" ") == (20, 5, 1, 0)
    assert press(" ", page=2, busy=True, pending=256) == (1, 0, 0, 0)
    assert tuple(keyboard_signal(route, 65)) == (0, 0, 0, 1)
    assert press(" ", focused=False) == (1, 0, 0, 0)
    assert tuple(keyboard_signal(route, 32, busy=True)) == (1, 0, 0, 0)
    assert press(" ", focused=False) == (5, 12, 0, 1)
    assert press(" ")[0] == 20
    keyboard_signal(route)
    assert press(" ")[0] == 20
    keyboard_signal(route, 32)
    assert keyboard_signal(route, 32)[3] == 1
    assert keyboard_signal(route, 32, captured=True)[3] == 0
    assert keyboard_signal(route, 32, busy=True)[3] == 0

    with TemporaryDirectory() as folder:
        path = Path(folder)/"document.kn"
        base = (HERE/"reference/split-black.kn").read_text().split("table messages {")[0]
        path.write_text(base + """table messages {
  thread id role body
  7 202 "assistant" "[one](/a)\\n\\n- [ ] go"
}
""")
        with connect(path) as w:
            events = []
            before = w.handover()

            def emit(*event):
                events.append(event)

            def send(key):
                op, arg, consume, treatment = press(key, focused=bool(w.link_focus or w.task_focus))
                assert op == 20
                if w.task_event(DOCUMENT_ACTIONS[arg], emit, on_link=emit) or consume:
                    return True
                assert treatment == 1
                return False

            assert send(65289) and w.link_focus
            assert send(ENTER) and events == [("/a", 0)]
            assert send(65289) and w.task_focus
            assert send(" ") and events[-1] == ("response-202", "b1", 13, True)
            assert press(" ", busy=True)[0] == 1
            keyboard_signal(route, 32)
            assert not send(65289) and not w.task_focus
            assert send(65056) and w.task_focus
            assert send(ESCAPE) and not w.task_focus
            assert len(events) == 2 and w.handover() == before


def deferred(route):
    pending = []

    def queue(key, **state):
        event = fields(key, busy=True, pending=len(pending), **state)
        assert tuple(route(*event)) == (16, 0, 0, 0)
        pending.append((key, event[0]))

    def replay(focused=False):
        key = pending.pop(0)[0]
        return route(*fields(key, pending=len(pending)), phase=3, targets=True, focused=focused)[0]

    for i in range(256):
        queue("雪" if i%2 else "x")
    assert tuple(route(*fields("z", busy=True, pending=256))) == (19, 0, 0, 0)
    for i in range(191):
        assert replay() == 5
    for i in range(191):
        queue("a", control=i%3)
    assert deferred_text(route, pending, int) == "雪" + "x雪"*32 + "a"*64
    assert not pending
    for key in ("A", "🙂", " ", LEFT, ENTER, ESCAPE, 65288, 65535):
        queue(key, shift=True)
    queue("z", control=1)
    queue("q", control=2)
    assert deferred_text(route, pending, int) == "A🙂 "

    # Release can arrive before replay. Only the first press in each
    # group may activate a control, even if the prior activation starts work.
    for _ in range(2):
        queue(" ")
        queue("x")
        queue(" ")
        keyboard_signal(route, 32, busy=True)
    for _ in range(2):
        assert replay(True) == 20 and replay() == 5 and replay() == 1
    assert route(*fields(" "))[0] == 5
    queue(" ")
    queue(" ")
    assert replay(True) == 20
    assert deferred_text(route, pending, int) == ""
    assert route(*fields(" ", busy=True))[0] == 1
    keyboard_signal(route, 32)
    queue(" ")
    queue(" ")
    keyboard_signal(route)
    assert replay() == replay() == 5
    assert not pending


def composition(route):
    from gtk_ime import Signal as S, Decision as D
    send = route.composition
    # Interleave keyboard deferral with a complete synchronous IME pass.
    assert route(*fields("a", busy=True))[0] == 16
    assert send(S.FILTER, value=6) == (D.IGNORE, 0)
    assert send(S.FILTER, value=2) == (D.HANDLE, 0)
    assert send(S.RETRIEVE) == (D.READ, 0)
    assert send(S.TICKET, value=0xffffffff) == (D.HANDLE, 0)
    assert send(S.DELETE) == (D.USE, 0xffffffff)
    assert send(S.DELETED) == (D.HANDLE, 0)
    assert send(S.START) == (D.BEGIN, 0)
    assert send(S.END, True) == (D.HANDLE, 0)
    assert send(S.COMMIT, True) == (D.HANDLE, 0)
    assert send(S.COMMITTED) == (D.HANDLE, 0)
    assert send(S.RESULT) == (D.HANDLE, 0)
    assert send(S.DELETE) == (D.IGNORE, 0)
    assert send(S.COMMIT) == (D.IGNORE, 0)
    assert deferred_text(route, [(None, 97)], int) == "a"


def malformed():
    def packet(*, extra=(0, 0, 0, 0, 0), **state):
        return KEY_EVENT.pack(*fields("a", **state), *extra)

    bad = [packet()[:-1], packet(page=11), packet(active=0), packet(busy=2)]
    for i in range(5):
        extra = [0]*5
        extra[i] = 5 if i == 0 else 2
        bad.append(packet(extra=extra))
    bad.extend((packet(extra=(3, 0, 0, 0, 0)), packet(extra=(4, 0, 0, 0, 0), pending=1),
                packet(busy=True, pending=1)))
    for tag, signal, marked, consumed, value in (
        (b"oops", 1, 0, 0, 1), (b"IME1", 2, 0, 0, 0), (b"IME1", 0, 0, 0, 0),
        (b"IME1", 1, 2, 0, 1), (b"IME1", 1, 0, 0, 7), (b"IME1", 1, 0, 1, 1),
        (b"IME1", 8, 1, 0, 0), (b"IME1", 10, 0, 0, 0), (b"IME1", 14, 1, 0, 0)):
        bad.append(IME_EVENT.pack(tag, signal, marked, 1, consumed, 0, value, 5))
    for data in bad:
        result = subprocess.run([HERE/"build/keyboard"], input=data, capture_output=True, timeout=3)
        assert result.returncode and not result.stdout, result


with keyboard_router() as route_key:
    shortcuts(route_key)
    editing(route_key)
    document_keys(route_key)
    deferred(route_key)
    composition(route_key)
clipboard()
malformed()
print("native keyboard routing, document focus, Space repeat, deferred input, page actions, Unicode editing and refusals passed")
