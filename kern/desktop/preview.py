"""One accepted delivery, one renderer. Keep all preview text on the private pipe."""
from dataclasses import dataclass, field
import re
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

    def _send(self, window, key, offset=0, chunk=b"", flag=False):
        if (key != 46 and self._window is not window) or window.task.poll() is not None:
            return False
        identity = struct.pack("<qq32s", self.thread, self.token, self.turn.encode("ascii"))
        header = struct.pack("<5I", key, self.pane, offset, int(flag), len(identity) + len(chunk))
        window.task.stdin.write(header + identity + chunk)
        window.task.stdin.flush()
        ack = window.task.stdout.read(4)
        if ack == bytes(4):
            return False
        if ack not in (b"\1\0\0\0", b"\2\0\0\0"):
            raise ValueError("Invalid preview response.")
        if key == 47:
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

    def activity(self, window, offset, frames, expand=False):
        if (type(offset) is not int or not 0 <= offset < MAX_ACTIVITY
                or type(frames) is not bytes or not 32 <= len(frames) <= 65536
                or offset + len(frames) > MAX_ACTIVITY):
            return False
        return self._send(window, 84, offset, frames, expand)

    def status(self, window, seconds, waiting):
        if type(seconds) is not int or not 0 <= seconds <= 4294967 or type(waiting) is not bool:
            return False
        return self._send(window, 86, seconds, flag=waiting)

    def clear(self, window):
        return self._send(window, 48)


@dataclass
class LiveReply:
    """UI-owned prefix for one confirmed turn across renderer replacements."""
    thread: int
    token: int
    turn: str
    data: bytes = field(default=b"", repr=False)
    handle: Preview | None = None
    offset: int = 0
    needs_binding: bool = False
    # Keep complete frames in bounded blocks for replay after a pane refresh.
    blocks: list[bytearray] = field(default_factory=list, repr=False)
    tool_bytes: int = 0
    expanded: bool = False
    last_status: tuple[int, bool] | None = None

    def reset(self):
        self.handle = None
        self.needs_binding = True
        self.last_status = None
        self.offset = 0

    def retire(self, window):
        handle, self.handle = self.handle, None
        self.data = b""
        self.blocks.clear()
        self.tool_bytes = 0
        self.expanded = False
        self.needs_binding = False
        if handle:
            handle.clear(window)

    def capture(self, window):
        if self.tool_bytes and self.handle:
            key = f"live-calls-{self.thread}"
            self.expanded = any(node.key == key for node in window.tree)
        return self.expanded

    def _tools(self, window, frames, replay):
        offset = self.tool_bytes
        if frames:
            if len(frames) > 65536 or offset + len(frames) > MAX_ACTIVITY:
                return False
            if not self.blocks or len(self.blocks[-1]) + len(frames) > 65536:
                self.blocks.append(bytearray())
            self.blocks[-1].extend(frames)
            self.tool_bytes += len(frames)
        if replay:
            offset = 0
            for block in self.blocks:
                if not self.handle.activity(window, offset, bytes(block), self.expanded and not offset):
                    return False
                offset += len(block)
        elif self.handle and frames:
            return self.handle.activity(window, offset, frames)
        return True

    def receive(self, window, update, grant):
        identity = self.thread, self.token, self.turn
        if (update.pane.thread, update.pane.token, update.turn) != identity:
            return
        replay = False
        if self.needs_binding:
            self.needs_binding = False
            if (grant and (grant.thread, grant.token, grant.turn) == identity
                    and grant.bind(window)):
                self.handle = grant
                replay = True
        status = update.seconds, update.review is not None
        if self.handle and update.seconds is not None and self.last_status != status:
            if self.handle.status(window, *status):
                self.last_status = status
        if not self._tools(window, update.activity, replay):
            self.retire(window)
            return
        if update.preview is not None:
            data = update.preview.encode()
            if len(data) > 65536 or not data.startswith(self.data):
                self.retire(window)
                return
            self.data = data
        # The worker reports the cumulative prefix. Only submit the unseen
        # tail, in at most four renderer frames even after a full reload.
        while self.handle and not self.handle.full and self.offset < len(self.data):
            chunk = self.data[self.offset:self.offset + 16384]
            if not self.handle.append(window, self.offset, chunk):
                self.retire(window)
                break
            self.offset += len(chunk)
