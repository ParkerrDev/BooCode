"""One accepted delivery, one renderer. Keep all preview text on the private pipe."""
from dataclasses import dataclass, field
import re
import struct

from delivery import Outcome, Phase
from delivery_wire import store


@dataclass
class Preview:
    pane: int
    thread: int
    token: int
    turn: str
    _window: object = field(default=None, init=False, repr=False)
    full: bool = field(default=False, init=False)

    @classmethod
    def accept(cls, outbox, editor, update):
        """Serialized worker only, after poll. Reject stale or already finished turns."""
        p = update.pane
        if (outbox.bound.get(editor.thread) is not update or p.thread != editor.thread
                or update.outcome != Outcome.ACCEPTED or p.phase != Phase.ACTIVE
                or p.stopping or update.reopen or not 0 < p.token < 2**63
                or not re.fullmatch("[a-f0-9]{32}", update.turn or "")):
            return None
        directory = outbox.delivery.directory
        order = store(directory, "layout").splitlines()
        if not 1 <= editor.pane < len(order) or order[editor.pane] != str(p.thread).encode():
            return None
        rows = store(directory, "table", "live_turns", 1).splitlines()
        if f'{p.thread} "{update.turn}" 0 0'.encode() not in rows[1:]:
            return None
        return cls(editor.pane, p.thread, p.token, update.turn)

    def _send(self, window, key, offset=0, chunk=b""):
        if (key != 46 and self._window is not window) or window.task.poll() is not None:
            return False
        identity = struct.pack("<qq32s", self.thread, self.token, self.turn.encode("ascii"))
        header = struct.pack("<5I", key, self.pane, offset, 0, len(identity) + len(chunk))
        window.task.stdin.write(header + identity + chunk)
        window.task.stdin.flush()
        ack = window.task.stdout.read(4)
        if ack == bytes(4):
            return False
        if ack not in (b"\1\0\0\0", b"\2\0\0\0"):
            raise ValueError("Invalid preview response.")
        self.full = ack[0] == 2
        window.receive()
        return True

    def bind(self, window):
        """Renderer owner only, on a refreshed running snapshot after status 44."""
        if self._window is not None:
            return False
        if not self._send(window, 46):
            return False
        self._window = window
        return True

    def append(self, window, offset, chunk):
        if (self.full or type(offset) is not int or not 0 <= offset < 65536
                or type(chunk) is not bytes or not 1 <= len(chunk) <= 16384):
            return False
        return self._send(window, 47, offset, chunk)

    def clear(self, window):
        return self._send(window, 48)
