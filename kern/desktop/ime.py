"""Synchronous composer callbacks. The platform owns focus and key filtering."""
from dataclasses import dataclass
from struct import iter_unpack, pack, unpack

ABSENT = 0xffffffff


def _request(window, event, ticket, x=0, y=0, text=""):
    window.request(event, ticket, x, y, text)
    data = window.task.stdout.read(4)
    if len(data) != 4:
        raise ValueError("Incomplete composition response.")
    result, = unpack("<I", data)
    if event != 55 and result:
        if event != 103 and (result > 2 or (result == 2 and event != 57)):
            raise ValueError("Invalid composition response.")
        window.receive()
    return result


@dataclass(frozen=True)
class Composition:
    """Keep this exact handle with callbacks until commit or cancellation."""
    owner: object
    ticket: int

    @classmethod
    def begin(cls, window, *, reconvert=False):
        ticket = _request(window, 103 if reconvert else 55, window.active, window.anchor, window.focus)
        return cls(window, ticket) if ticket else None

    def preedit(self, window, text, cursor=None, end=None, *, clauses=(), pango=False):
        """Replace the entire mark. Cursor positions count scalars, clauses use UTF-8 bytes."""
        if window is not self.owner or len(text) > 16384 or len(text.encode()) > 16384:
            return False
        x = y = ABSENT
        if cursor is not None:
            end = cursor if end is None else end
            if not 0 <= cursor <= len(text) or not 0 <= end <= len(text):
                return False
            x, y = cursor, end
        elif end is not None:
            return False
        if clauses:
            if len(clauses) > 16384:
                return False
            data = bytearray(text.encode())
            limit = 15 if pango else 1
            for a, b, style in clauses:
                if not (0 <= a <= ABSENT and 0 <= b <= ABSENT and 0 <= style <= limit):
                    return False
                data.extend(pack("<III", a, b, style))
            data.extend(pack("<I", len(clauses)))
            return _request(window, 151 if pango else 99, self.ticket, x, y, data) == 1
        return _request(window, 94, self.ticket, x, y, text) == 1

    def commit(self, window, text):
        """True for a changed draft, False for accepted no-op, None for refusal."""
        if window is not self.owner or len(text) > 131072 or len(text.encode()) > 131072:
            return None
        result = _request(window, 57, self.ticket, text=text)
        return result == 2 if result else None

    def cancel(self, window, *, history=False):
        return window is self.owner and _request(window, 58, self.ticket, int(history)) == 1


def clauses(window):
    """Read normalized mark-relative UTF-8 spans in platform order."""
    window.request(100, 0, 0, 0, "")
    stream = window.task.stdout
    prefix = stream.read(4)
    if len(prefix) != 4 or (count := int.from_bytes(prefix, "little")) > 16384:
        raise ValueError("Invalid clause count.")
    data = stream.read(count * 12)
    if len(data) != count * 12:
        raise ValueError("Incomplete clauses.")
    return tuple(iter_unpack("<III", data))


def ranges(window):
    """Exact mark, expanded underline and target in displayed UTF-8 bytes."""
    window.request(59, 0, 0, 0, "")
    data = window.task.stdout.read(24)
    if len(data) != 24:
        raise ValueError("Incomplete composition ranges.")
    values = unpack("<6I", data)
    return values[:2], values[2:4], values[4:]


def surrounding(window):
    """Return a one-use ticket, origin and directed selection within committed UTF-8."""
    window.request(97, window.active, window.anchor, window.focus, "")
    stream = window.task.stdout
    prefix = stream.read(4)
    if len(prefix) != 4:
        raise ValueError("Incomplete surrounding text ticket.")
    ticket, = unpack("<I", prefix)
    if not ticket:
        return None
    header = stream.read(16)
    if len(header) != 16:
        raise ValueError("Incomplete surrounding text header.")
    start, anchor, focus, size = unpack("<4I", header)
    if size > 4096 or max(anchor, focus) > size or start + size > 131072:
        raise ValueError("Invalid surrounding text bounds.")
    data = stream.read(size)
    if len(data) != size or any(i < size and data[i] & 192 == 128 for i in (anchor, focus)):
        raise ValueError("Invalid surrounding text selection.")
    return ticket, start, anchor, focus, data.decode()


def delete_surrounding(window, ticket, offset, count):
    # The renderer consumes the ticket even on refusal. Encode values
    # outside the wire format as an invalid request without wrapping.
    if not -(1 << 31) <= offset < 1 << 31 or not 0 <= count <= ABSENT:
        offset = count = 0
    return _request(window, 98, ticket, offset & 0xffffffff, count) == 1
