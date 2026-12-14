"""Transient Grok review state for one accepted bound watcher."""
from dataclasses import dataclass, field
from enum import Enum
import os
import re
from struct import Struct
from time import monotonic_ns

HEADER = Struct("<4sIqq32s32s")
ACTION = Struct("<cq32s32s")
MAX_RECORD = HEADER.size + 8192
READ_SIZE = 16384


@dataclass(frozen=True, slots=True, eq=False)
class Review:
    thread: int
    turn: str
    ticket: str = field(repr=False)
    description: str = field(repr=False)
    expires_ns: int


class Decision(Enum):
    DENY = b"N"
    ALLOW_ONCE = b"Y"


class DecisionResult(Enum):
    SENT = "sent"
    INVALID = "invalid"
    STALE = "stale"
    EXPIRED = "expired"
    BLOCKED = "blocked"
    CLOSED = "closed"


class Reviews:
    def __init__(self):
        self.request = None
        self.outstanding = None
        self.seen = set()
        self.closed = False

    def close(self):
        self.closed = True
        self.request = None

    @property
    def current(self):
        if self.request and monotonic_ns() < self.request.expires_ns:
            return self.request
        return None

    def consume(self, data, thread, turn):
        """Consume only complete binary records between started and completion."""
        pos = 0
        while data.startswith(b"P3R1", pos) and len(data)-pos >= HEADER.size:
            _, size, tid, expires, key, ticket = HEADER.unpack_from(data, pos)
            if (tid != thread or key != turn.encode("ascii") or expires <= 0 or size > 8192
                    or not re.fullmatch(rb"[a-f0-9]{32}", ticket)):
                raise ValueError("Invalid permission binding.")
            start = pos + HEADER.size
            if len(data) < start + size:
                break
            pos = start + size
            if size:
                description = data[start:pos].decode("utf-8")
                # At most one new offer per native Grok event.
                if (self.outstanding or ticket in self.seen or len(self.seen) >= 262144
                        or "\0" in description or not description.startswith("Grok · ")):
                    raise ValueError("Invalid permission request.")
                self.seen.add(ticket)
                self.outstanding = (ticket, expires)
                if not self.closed:
                    self.request = Review(thread, turn, ticket.decode("ascii"), description, expires)
            else:
                if self.outstanding != (ticket, expires):
                    raise ValueError("Invalid permission clear.")
                self.outstanding = self.request = None
        return data[pos:]

    def decide(self, task, request, decision):
        if (request is not self.request or
                self.outstanding != (request.ticket.encode("ascii"), request.expires_ns)):
            return DecisionResult.STALE
        self.request = None
        if monotonic_ns() >= request.expires_ns:
            return DecisionResult.EXPIRED
        if self.closed or task.poll() is not None or task.stdin.closed:
            self.close()
            return DecisionResult.CLOSED
        frame = ACTION.pack(decision.value, request.thread, request.turn.encode(), request.ticket.encode())
        # A single nonblocking write. Never queue or retry a user's choice.
        try:
            if os.write(task.stdin.fileno(), frame) == len(frame):
                return DecisionResult.SENT
        except BlockingIOError:
            return DecisionResult.BLOCKED
        except OSError:
            pass
        self.close()
        task.stdin.close()
        return DecisionResult.CLOSED
