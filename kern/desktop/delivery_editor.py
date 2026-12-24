"""Immutable composer snapshots for crossing the desktop worker boundary."""
from dataclasses import dataclass, field
from struct import Struct, pack

from host import transfer_packet
from recovery import status

ROW = Struct("<3q6I")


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
        header = pack("<I3q5I", 6, self.project, self.thread, self.parent, self.pane,
                      self.anchor, self.caret, self.space, replacement is not None)
        data = (self.text if replacement is None else replacement).encode()
        verb, _, row = transfer_packet(header + data).partition(b" ")
        if verb not in (b"put", b"clear") or not row.endswith(b"\n"):
            raise ValueError("Invalid editor checkpoint.")
        with recovery.request(verb.decode("ascii"), row + data) as task:
            revision, _ = status(task, b"ok")
            if revision != recovery.revision + 1:
                raise ValueError("Invalid delivery checkpoint revision.")
            recovery.revision = revision


def current_editor(window, slot):
    """Read one composer directly, including its share of the common budget."""
    data = window.editors(slot)
    if len(data) < ROW.size:
        raise ValueError("Incomplete editor record.")
    *owner, start, n, space = ROW.unpack_from(data)
    if owner[3] != slot or start != ROW.size or start+n != len(data):
        raise ValueError("Invalid editor record.")
    return Editor(*owner, data[start:].decode(), space)


def editors(snapshot: bytes) -> tuple[Editor, ...]:
    """Resolve native offsets against the exact snapshot submitted for indexing."""
    index = transfer_packet(pack("<I", 5) + snapshot)
    if not 0 < len(index) <= ROW.size*4 or len(index) % ROW.size:
        raise ValueError("Invalid editor index.")
    return tuple(Editor(*owner, snapshot[start:start+n].decode(), space)
                 for *owner, start, n, space in ROW.iter_unpack(index))


@dataclass(frozen=True)
class Change:
    before: Editor
    text: str = field(repr=False)

    def apply(self, window) -> bool:
        """UI thread only. A changed editor wins, including a changed selection."""
        return window.change_editor(self.before, self.text)
