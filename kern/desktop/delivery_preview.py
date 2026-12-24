"""One best-effort preview pipe per bound watch. Never a delivery result."""
import os
from pathlib import Path
import socket
from struct import Struct, pack, unpack
import subprocess


FRAME = Struct("<II")
MAX_ACTIVITY = 512 * 1024


class Preview:
    def __init__(self, activity=False, *, decoder=None, desktop=False):
        self.decoder = decoder or Path(__file__).parent / "build/preview-wire"
        self.task = self.pipe = self.stream = None
        self.magic = b"P3P3" if desktop else b"P3P2" if activity else b"P3P1"
        self.activity = self.events = b""
        # The terminal consumes ordered events. The UI asks for renderer packets.
        self.ordered = False
        self.reader = None
        self.size = self.frames = 0
        self.text = ""

    def open(self):
        try:
            self.reader, writer = os.pipe2(os.O_CLOEXEC | os.O_NONBLOCK)
        except OSError:
            return None
        return writer

    def _detach(self):
        if self.reader is not None:
            try:
                os.close(self.reader)
            except OSError:
                pass
            self.reader = None

    def close(self):
        self._detach()
        self.activity = self.events = b""
        if self.stream:
            self.stream.close()
            self.stream = None
        if self.pipe:
            self.pipe.close()
            self.pipe = None
        if self.task:
            with self.task:
                try:
                    self.task.wait(timeout=1)
                except subprocess.TimeoutExpired:
                    self.task.kill()
            self.task = None
        self.text = ""

    def read(self, turn, replay=None):
        """Use None for ordinary readers, False for a UI delta and True for a full replay."""
        self.activity = self.events = b""
        chunk = b""
        try:
            if self.reader is not None:
                try:
                    chunk = os.read(self.reader, 16384)
                    if not chunk:
                        self._detach()
                        if replay is None:
                            self.close()
                except BlockingIOError:
                    pass
            if chunk or (replay and self.task):
                return self._consume(turn, chunk, replay)
        except (OSError, ValueError):
            self.close()
        return None

    def _consume(self, turn, chunk, replay=None):
        if not self.task:
            self.pipe, child = socket.socketpair()
            with child:
                self.pipe.settimeout(2)
                self.stream = self.pipe.makefile("rb")
                self.task = subprocess.Popen([self.decoder], stdin=child, stdout=child, stderr=subprocess.DEVNULL)
        flags = (self.magic == b"P3P2") + 2*int(self.ordered)
        if replay is not None:
            flags += 8 + 16*int(replay)
        desktop = self.magic == b"P3P3"
        if desktop:
            if replay is None or self.ordered:
                raise ValueError("Desktop preview requires a renderer.")
            flags += 3
        key = turn.encode("ascii")
        if len(key) != 32 or len(chunk) > 16384 or (not chunk and not replay):
            raise ValueError("Invalid preview request.")
        self.pipe.sendall(pack("<II32s", len(chunk), flags, key) + chunk)
        header = self.stream.read(16)
        if len(header) != 16:
            raise ValueError("Preview decoder closed.")
        text, span, self.size, self.frames = unpack("<4I", header)
        if replay is not None:
            if text > 1:
                raise ValueError("Invalid preview status.")
            if text:
                self._detach()
            text = 0
        capacity = 2097152 if desktop else 65536
        limit = MAX_ACTIVITY + capacity + 12 if replay is not None else 20484
        if text > self.size or self.size > capacity or self.frames > (capacity if desktop else 512) or span > limit:
            raise ValueError("Invalid preview response.")
        data = self.stream.read(text + span)
        if len(data) != text + span:
            raise ValueError("Short preview response.")
        if self.ordered or replay is not None:
            self.events = data
        else:
            self.activity = data[text:]
            if text:
                self.text = data[:text].decode()
                return self.text
        return None
