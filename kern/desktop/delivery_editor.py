"""Immutable composer snapshots for crossing the desktop worker boundary."""
from dataclasses import dataclass, field
from io import BytesIO

from recovery import status


@dataclass(frozen=True)
class Editor:
    project: int
    thread: int
    parent: int
    pane: int
    anchor: int
    caret: int
    text: str = field(repr=False)
    space: int = field(repr=False, compare=False)

    def checkpoint(self, recovery, replacement=None):
        """Use a single identity. A stale copy of another pane must never be published."""
        key = f"{self.project} {self.thread} {self.parent} {self.pane}"
        data = (self.text if replacement is None else replacement).encode()
        n = len(data)
        if n > self.space:
            raise ValueError("Recovered text exceeds the open editor budget.")
        a, c = (self.anchor, self.caret) if replacement is None else (n, n)
        row = f"{key} {a} {c} {n}\n".encode() + data if n else f"{key}\n".encode()
        with recovery.request("put" if n else "clear", row) as task:
            revision, _ = status(task, b"ok")
            if revision != recovery.revision + 1:
                raise ValueError("Invalid delivery checkpoint revision.")
            recovery.revision = revision


def editors(snapshot: bytes) -> tuple[Editor, ...]:
    """Decode Window.editors(), whose positions and lengths are UTF-8 byte counts."""
    if not 2 <= len(snapshot) <= 262786:
        raise ValueError("Invalid editor snapshot length.")
    source = BytesIO(snapshot)
    count = int(source.readline(3))
    if not 1 <= count <= 4:
        raise ValueError("Expected one through four workspace editors.")
    result = []
    total = 0
    for slot in range(1, count + 1):
        row = source.readline(160)
        project, thread, parent, pane, anchor, caret, n = map(int, row.split())
        if (not row.endswith(b"\n") or pane != slot or min(project, thread) < 1 or parent < 0
                or max(project, thread, parent) >= 2**63 or any(e[1] == thread for e in result)
                or not 0 <= anchor <= n or not 0 <= caret <= n or total+n > 262144):
            raise ValueError("Invalid workspace editor identity or range.")
        data = source.read(n)
        if len(data) != n or b"\0" in data:
            raise ValueError("Invalid workspace draft.")
        data[:anchor].decode()
        data[:caret].decode()
        result.append((project, thread, parent, pane, anchor, caret, data.decode(), n))
        total += n
    if source.read(1):
        raise ValueError("Trailing workspace draft data.")
    return tuple(Editor(*row[:-1], 262144-total+row[-1]) for row in result)


@dataclass(frozen=True)
class Change:
    before: Editor
    text: str = field(repr=False)

    def apply(self, window) -> bool:
        """UI thread only. A changed editor wins, including a changed selection."""
        before = self.before
        current = editors(window.editors())
        if before not in current or len(self.text.encode()) > current[before.pane-1].space:
            return False
        if self.text:
            if before.text:
                return False
            n = len(self.text.encode())
            window.send(31, before.pane, n, n, self.text)
            return editors(window.editors())[before.pane-1].text == self.text
        active = window.active
        if active != before.pane:
            window.send(29, before.pane)
        try:
            if before.text:
                window.send(11, 2, value="a")
                window.send(6)
        finally:
            if active != before.pane:
                window.send(29, active)
        return editors(window.editors())[before.pane-1].text == self.text
