"""One accepted delivery, one renderer. Keep all preview text on the private pipe."""
from dataclasses import dataclass, field
import struct

from delivery import Outcome, Phase
from delivery_preview import MAX_ACTIVITY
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
                or not isinstance(update.turn, str) or len(update.turn) != 32 or not update.turn.isascii()):
            return None
        if store(outbox.delivery.directory, "preview-current", p.thread, editor.pane,
                 data=update.turn.encode()) != b"1\n":
            return None
        return cls(editor.pane, p.thread, p.token, update.turn)

    def _send(self, window, key, offset=0, chunk=b"", flag=False):
        binding = key == 46 or (key == 107 and bool(flag & 4))
        if self._window is not (None if binding else window) or window.task.poll() is not None:
            return False
        identity = struct.pack("<qq32s", self.thread, self.token, self.turn.encode("ascii"))
        header = struct.pack("<5I", key, self.pane, offset, int(flag), len(identity) + len(chunk))
        window.task.stdin.write(header + identity + chunk)
        window.task.stdin.flush()
        ack = window.task.stdout.read(4)
        if ack == bytes(4):
            return False
        if key == 107 and not binding and ack == struct.pack("<I", 3):
            return True
        if ack != b"\1\0\0\0" and (key != 47 or ack != b"\2\0\0\0"):
            raise ValueError("Invalid preview response.")
        if binding:
            self._window = window
        if key == 47:
            self.full = ack[0] == 2
        window.receive()
        return True

    def bind(self, window):
        """Renderer owner only, on a refreshed running snapshot after status 44."""
        return self._send(window, 46)

    def poll(self, window, update, bind, expanded):
        clock = 0 if update.seconds is None else update.seconds + 1
        flags = int(expanded) | (2 if clock and update.review is not None else 0) | (4 if bind else 0)
        return self._send(window, 107, clock, update.batch, flags)

    def append(self, window, offset, chunk):
        if (self.full or type(offset) is not int or not 0 <= offset < 65536
                or type(chunk) is not bytes or not 1 <= len(chunk) <= 16384):
            return False
        return self._send(window, 47, offset, chunk)

    def activity(self, window, offset, frames, expand=False):
        if (type(offset) is not int or not 0 <= offset < MAX_ACTIVITY
                or type(frames) is not bytes or not 32 <= len(frames) <= 65536
                or offset + len(frames) > MAX_ACTIVITY):
            return False
        return self._send(window, 84, offset, frames, expand)

    def batch(self, window, data, expanded):
        return self._send(window, 106, chunk=data, flag=expanded)

    def status(self, window, seconds, waiting):
        if type(seconds) is not int or not 0 <= seconds <= 4294967 or type(waiting) is not bool:
            return False
        return self._send(window, 86, seconds, flag=waiting)

    def clear(self, window):
        return self._send(window, 48)


@dataclass
class LiveReply:
    """A UI binding to one confirmed turn. The decoder owns replay data."""
    thread: int
    token: int
    turn: str
    handle: Preview | None = None
    needs_binding: bool = False
    expanded: bool = False

    def reset(self):
        self.handle = None
        self.needs_binding = True

    def retire(self, window):
        handle, self.handle = self.handle, None
        self.expanded = False
        self.needs_binding = False
        if handle:
            handle.clear(window)

    def capture(self, window):
        if self.handle:
            key = f"live-calls-{self.thread}"
            self.expanded = any(node.key == key for node in window.tree)
        return self.expanded

    def receive(self, window, update, grant):
        identity = self.thread, self.token, self.turn
        if (update.pane.thread, update.pane.token, update.turn) != identity:
            return
        bind, self.needs_binding = self.needs_binding, False
        if bind:
            if not grant or (grant.thread, grant.token, grant.turn) != identity:
                return
            self.handle = grant
        if self.handle and not self.handle.poll(window, update, bind, self.expanded):
            self.retire(window)
