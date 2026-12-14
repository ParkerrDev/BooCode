"""Synchronous composer callbacks. The platform owns focus and key filtering."""
from copy import copy
from dataclasses import dataclass
from struct import unpack

ABSENT = 0xffffffff


def _request(window, event, ticket, x=0, y=0, text=""):
    window.request(event, ticket, x, y, text)
    data = window.task.stdout.read(4)
    if len(data) != 4:
        raise ValueError("Incomplete composition response.")
    result, = unpack("<I", data)
    if event != 55 and result:
        if result > 2 or (result == 2 and event != 57):
            raise ValueError("Invalid composition response.")
        window.receive()
    return result


@dataclass(frozen=True)
class Composition:
    """Keep this exact handle with callbacks until commit or cancellation."""
    owner: object
    ticket: int

    @classmethod
    def begin(cls, window):
        ticket = _request(window, 55, window.active, window.anchor, window.focus)
        return cls(window, ticket) if ticket else None

    def preedit(self, window, text, cursor=None, end=None):
        """Replace the entire mark. Positions count Unicode characters from zero."""
        if window is not self.owner or len(text) > 16384 or len(text.encode()) > 16384:
            return False
        x = y = ABSENT
        if cursor is not None:
            end = cursor if end is None else end
            if not 0 <= cursor <= len(text) or not 0 <= end <= len(text):
                return False
            x, y = len(text[:cursor].encode()), len(text[:end].encode())
        elif end is not None:
            return False
        return _request(window, 56, self.ticket, x, y, text) == 1

    def commit(self, window, text):
        """True for a changed draft, False for accepted no-op, None for refusal."""
        if window is not self.owner or len(text) > 131072 or len(text.encode()) > 131072:
            return None
        result = _request(window, 57, self.ticket, text=text)
        return result == 2 if result else None

    def cancel(self, window):
        return window is self.owner and _request(window, 58, self.ticket) == 1


def ranges(window):
    """Exact mark, expanded underline and target in displayed UTF-8 bytes."""
    window.request(59, 0, 0, 0, "")
    data = window.task.stdout.read(24)
    if len(data) != 24:
        raise ValueError("Incomplete composition ranges.")
    values = unpack("<6I", data)
    return values[:2], values[2:4], values[4:]


def underlines(window, scroll, size):
    # Query 36 accepts any directed selection. Keep the actual frame's
    # collapsed caret intact while measuring the spans at its scroll.
    probe = copy(window)
    for weight, (start, end) in enumerate(ranges(window)[1:], 1):
        if start >= end:
            continue
        probe.anchor, probe.focus = start, end
        field = probe.geometry(scroll, size)
        if field:
            for row in field.lines:
                x, y, width, height = row.selection
                if width and height:
                    yield x, y + max(0, height-weight), width, min(height, weight)
