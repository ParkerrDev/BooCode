"""One best-effort preview pipe per bound watch. Never a delivery result."""
import os
from struct import Struct


FRAME = Struct("<II")


class Preview:
    def __init__(self):
        self.reader = None
        self.pending = bytearray()
        self.turn = None
        self.size = self.frames = 0
        self.text = ""

    def open(self):
        try:
            self.reader, writer = os.pipe2(os.O_CLOEXEC | os.O_NONBLOCK)
        except OSError:
            return None
        return writer

    def close(self):
        if self.reader is not None:
            try:
                os.close(self.reader)
            except OSError:
                pass
            self.reader = None
        self.pending.clear()
        self.text = ""

    def read(self, turn):
        """Consume at most one chunk per accepted poll. Drop a broken channel."""
        if self.reader is None:
            return None
        try:
            chunk = os.read(self.reader, 16384)
            if chunk:
                return self._consume(turn, chunk)
        except BlockingIOError:
            return None
        except (OSError, ValueError):
            pass
        self.close()
        return None

    def _consume(self, turn, chunk):
        self.pending.extend(chunk)
        if self.turn is None:
            if len(self.pending) < 36:
                return None
            if self.pending[:36] != b"P3P1" + turn.encode("ascii"):
                raise ValueError("Wrong preview turn.")
            self.turn = turn
            del self.pending[:36]
        if turn != self.turn:
            raise ValueError("Preview turn changed.")
        additions = []
        while len(self.pending) >= FRAME.size:
            offset, size = FRAME.unpack_from(self.pending)
            if (offset != self.size or not 1 <= size <= 4088
                    or offset + size > 65536 or self.frames >= 512):
                raise ValueError("Invalid preview extent.")
            end = FRAME.size + size
            if len(self.pending) < end:
                break
            text = self.pending[FRAME.size:end].decode("utf-8")
            if "\0" in text:
                raise ValueError("Invalid preview text.")
            additions.append(text)
            del self.pending[:end]
            self.size += size
            self.frames += 1
        if additions:
            self.text += "".join(additions)
            return self.text
        return None
