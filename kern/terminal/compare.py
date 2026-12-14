"""Check the actual screen records, without a terminal emulator or GTK."""
from contextlib import contextmanager
import fcntl
import os
from pathlib import Path
import re
import shutil
from struct import pack, unpack
import subprocess
import sys

HERE = Path(__file__).resolve().parent
STORE = HERE.parent / "store/reference"
ORACLE = HERE / "reference"
sys.path.insert(0, os.environ["KERN_TREE"])
from forms.log import MAGIC, Delete, Put, record
from forms.table import parse

CLEAR = b"\x1b[0m\x1b[2J"
PINK = b"0;1;38;5;211"
ROW = re.compile(rb"\x1b\[(\d+);(\d+)H\x1b\[(0|0;38;5;245|0;1;38;5;211)m([^\x1b]*)")
B, TAB, QUIT = b"\x02", b"\t", b"\x11"
UP, DOWN, LEFT, RIGHT = (b"\x1b[" + bytes([code]) for code in b"ABDC")
PAGE_UP, PAGE_DOWN = b"\x1b[5~", b"\x1b[6~"
HOME, END = b"\x1b[H", b"\x1b[F"


def frame(data):
    assert data.startswith(CLEAR), repr(data[:80])
    offset = len(CLEAR)
    result = {}
    while offset < len(data):
        found = ROW.match(data, offset)
        assert found, repr(data[offset:offset+100])
        y, x, style, body = found.groups()
        text = body.decode()
        assert not re.search(r"[\x00-\x1f\x7f-\x9f\u061c\u200e\u200f\u2028-\u202e\u2066-\u206f\ufeff]", text)
        point = int(x)-1, int(y)-1
        assert point not in result, point
        result[point] = (style, text)
        offset = found.end()
    return result


def synthetic(root, name, changes=()):
    path = shutil.copytree(STORE / "store", root / name)
    if changes:
        (path / "log.ktl").write_bytes(MAGIC + record(changes))
    return path


def thread(n, title, provider="Codex"):
    return Put("threads", 1, (n, 1, None, title, provider, "idle", None))


def message(n, owner, body):
    return Put("messages", 1, (n, owner, "user", body, None))


@contextmanager
def client(binary, store, *ids):
    with subprocess.Popen([binary, store, *map(str, ids)], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE) as task:
        def send(data=b"", w=120, h=22):
            task.stdin.write(pack("<III", w, h, 4097 if data is None else len(data)) + (data or b""))
            task.stdin.flush()
            header = task.stdout.read(8)
            if len(header) < 8:
                raise AssertionError(task.stderr.read())
            n, waiting = unpack("<II", header)
            assert 0 < n <= 4194304 and waiting <= 2
            body = task.stdout.read(n)
            assert len(body) == n
            return frame(body)
        try:
            yield send
        finally:
            task.stdin.close()
            assert task.wait(timeout=6) == 0, task.stderr.read()
            assert not task.stderr.read()


def geometry(root, binary):
    data = synthetic(root, "grid", [thread(n, "X" * 600) for n in range(61, 65)])
    cases = (ORACLE / "geometry.out").read_text().splitlines()
    for case in cases:
        count, w, h, dx, dy, zoom, *areas = map(int, case.split())
        with client(binary, data, *range(61, 61+count)) as send:
            actions = (B + (LEFT if dx < 0 else RIGHT)) * abs(dx)
            actions += (B + (UP if dy < 0 else DOWN)) * abs(dy)
            rows = send(actions + b"\x1a" * zoom, w, h)
            actual = []
            for (x, y), (style, text) in rows.items():
                if re.match("[1-4]  X", text):
                    i = int(text[0])-1
                    top = next(j for (u, j), (_, line) in rows.items()
                               if u == x and j <= y and line.startswith(" Codex") and
                               not any((u, k) in rows and rows[u, k][1].startswith(" Codex")
                                       for k in range(j+1, y)))
                    assert (style == PINK) == (i == count-1)
                    actual.extend([i, x, top, len(text), y-top+1])
            assert actual == areas, (case, actual)
    print(f"terminal: {len(cases)} Rust rectangles from rendered panes, splits, zoom and short screens")


def history(data, binary):
    commands = {"up": PAGE_UP, "down": PAGE_DOWN, "home": HOME, "end": END, "tail": b"\x1a", "resize": b""}
    cases = (ORACLE / "history.out").read_text().split("@ ")[1:]
    with client(binary, data, 2) as send:
        for case in cases:
            header, *lines = case.splitlines()
            w, h, op = header.split()
            result = send(commands[op], int(w), int(h)+3)
            actual = [text for (x, y), (_, text) in result.items() if 1 <= y <= int(h)]
            assert actual == [line[1:-1] for line in lines], (header, actual, lines)
    print(f"terminal: {len(cases)} Rust transcript views, UTF-8 cells, anchoring, Home and End")


def workspace(data, binary):
    for name in ("workspace", "workspace-grid"):
        source = (STORE / f"{name}.out").read_text()
        def table(key):
            body = source.split("table " + key + " {\n", 1)[1].split("\n}\n", 1)[0]
            return parse(body + "\n").rows
        threads = {t[0]: t for t in table("threads")}
        panes = table("panes")
        ids = [] if name == "workspace" else [p[2] for p in panes]
        with client(binary, data, *ids) as send:
            rows = send(w=160, h=25)
            for slot, project, ident, provider, *_ in panes:
                x, y = (slot-1) % 2 * 80, (slot-1) // 2 * 12
                _, owner, title, profile, _, status = threads[ident]
                assert (project, provider) == (owner, profile)
                assert rows[x, y][1] == f" {profile}  /  {ident}   {status}"
                assert (rows[x, y][0] == PINK) == (slot == len(panes))
                assert rows[x, y+(23 if len(panes)==2 else 11)][1] == f"{slot}  {title}"
    print("terminal: saved and explicit Rust desktop workspace identities, order, labels and status")


def picker(data, binary):
    stored = parse((STORE / "threads.out").read_text()).rows
    with client(binary, data) as send:
        first = send()
        assert first[0, 0][1] == " Grok  /  2   failed"
        assert first[60, 0] == (PINK, " OpenCode  /  11   running")
        assert send(TAB)[0, 0][0] == PINK
        assert send(B+b"2")[60, 0][0] == PINK
        rows = send(b"\x0b\r", 110, 70)
        for i, (ident, _, _, title, provider, *_, url) in enumerate(stored):
            suffix = "   PR #" + url.split("/")[-1] if url else ""
            label = re.sub(r"[\x00-\x1f\x7f-\x9f]", "", f"{provider}  /  {ident}   {title}{suffix}")
            assert rows[7, 3+i][1][2:] == label[:94], (ident, rows[7, 3+i], label)
        assert "No matches" in send(b"not found")[12, 3][1]
        send(b"\x1b")
        assert send(None)[0, 0][1].startswith(" Grok")
        send(b"\x0f\xc3")
        assert "58   Ün" in send(b"\xbcN")[12, 3][1]
        send(b"\x7f")
        assert "58   Ün" in send(UP)[12, 3][1]
        assert "58   failed" in send(b"\r")[0, 10][1]
        assert send(b"\x0f\r")[60, 10][0] == PINK
        assert "Close a pane" in send(b"\x0f"+DOWN+b"\r")[0, 21][1]
        send(b"\x1b")
        send(None)
        assert send(b"\x17")[0, 10][0] == PINK
        assert send(b"\x0f  /  11  \r")[60, 0][0] == PINK
        assert send(b"\x0b"+DOWN+b"\r")[0, 0][1].startswith(" OpenCode")
        assert send(w=7, h=3)[0, 0][1] == "Resize "
        assert not send(w=0, h=0)
        assert send(w=65535, h=65535)[0, 255][1].startswith(" ^Q")
    print("terminal: saved workspace, all 60 Rust thread labels, filtering, focus, close and full grid")


def pages(root, binary):
    rows = [thread(61, "history")]
    rows.extend(message(2000+i*2, 61, f"msg {i:03}") for i in range(260))
    rows.extend(message(2001+i*2, 2, "unrelated") for i in range(260))
    data = synthetic(root, "pages", rows)
    with client(binary, data, 61) as send:
        assert "older" in send()[0, 0][1]
        assert send(HOME)[0, 1][1] == "user   msg 132"
        assert send(PAGE_UP)[0, 18][1] == "user   msg 131"
        assert "History" in send()[0, 0][1]
        assert send(B+PAGE_UP)[0, 1][1] == "user   msg 000"
        assert send(B+PAGE_DOWN)[0, 1][1] == "user   msg 004"
        assert send(END)[0, 18][1] == "user   msg 259"
        with (data / "lock").open() as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            with (data / "log.ktl").open("ab") as log:
                log.write(record([message(3000, 61, "saved later")]) + b"torn")
        assert send()[0, 18][1] == "user   msg 259"
        assert send(b"\x12")[0, 18][1] == "user   saved later"
    print("terminal: three native pages, interleaved IDs, unlocked wait and reloading a torn log")


def safeguards(root, binary):
    dirty = "\x1b]52;c;abc\x07\x1b[2J\x9b31m\u202e\u2066hello\x7f\t\r"
    data = synthetic(root, "dirty", [
        thread(61, dirty, dirty), message(5000, 61, dirty),
        Put("attachments", 1, (500, 5000, None, dirty + "猫", "text/plain", 3, b"abc")),
    ])
    with client(binary, data, 61) as send:
        rows = send()
        assert "hello" in rows[0, 0][1] and "hello" in rows[0, 1][1]
        assert " (3 bytes)" in "".join(line for _, line in rows.values())
        assert "hello" in send(b"\x0f")[12, 3][1]
    for ids in (["0"], ["2", "2"], ["99999"], ["bad"], ["1"]*5):
        p = subprocess.run([binary, data, *ids], input=b"", timeout=6, capture_output=True)
        assert p.returncode == 2 and not p.stdout
        assert b"terminal:" in p.stderr or b"invalid number" in p.stderr
    for raw in (b"short", pack("<III", 80, 25, 4)+b"a", pack("<III", 1, 1, 4098)):
        p = subprocess.run([binary, data], input=raw, capture_output=True, timeout=6)
        assert p.returncode == 2 and not p.stdout
    print("terminal: control filtering, attachment escaping and invalid threads and events")


def limits(root, binary):
    clear = [Delete("panes", (i,)) for i in (0, 1)]
    store = synthetic(root, "fallback", clear)
    with client(binary, store) as send:
        assert "60   idle" in send()[0, 0][1]
        assert "Search is limited" in send(b"\x0f" + b"X"*513)[0, 21][1]
    store = synthetic(root, "empty", [*clear, *(Delete("threads", (i,)) for i in range(1, 61))])
    with client(binary, store) as send:
        assert send()[0, 0][1] == "No conversations"
        assert send(b"\x0f")[12, 3][1] == "No matches"
    body = "x" * 2097152
    store = synthetic(root, "boundary", [thread(61, "long"), message(5000, 61, body), message(5001, 61, "last")])
    with client(binary, store, 61) as send:
        assert "older" in send()[0, 0][1]
        assert send(PAGE_UP)[0, 1][1].startswith("xxxxx")
        assert send(B+PAGE_DOWN)[0, 1][1] == "user   last"
    store = synthetic(root, "oversized", [thread(61, "long"), message(5000, 61, body+"!")])
    p = subprocess.run([binary, store, "61"], input=pack("<III", 80, 12, 0), capture_output=True, timeout=5)
    assert p.returncode == 2 and not p.stdout and b"page limit" in p.stderr
    print("terminal: empty view, fallback, filter cap, exact 2 MiB page and refusal one byte over")


def main(root):
    binary = root / ".build/terminal"
    data = synthetic(root, "import")
    workspace(data, binary)
    history(data, binary)
    picker(data, binary)
    geometry(root, binary)
    pages(root, binary)
    safeguards(root, binary)
    limits(root, binary)


if __name__ == "__main__":
    main(Path(sys.argv[1]))
