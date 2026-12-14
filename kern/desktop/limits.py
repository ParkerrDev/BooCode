"""Transport explicitly supplied native limits tables. No account or store connection."""
from pathlib import Path
import time

from host import Display, HERE, Workspace

EMPTY = b"""table limit_accounts {
kind name enabled signed_in plan status credits expires
}
table limit_windows {
owner label used minutes reset credit
}
"""


def limits_page(scene, path=None, *, now=None):
    if not isinstance(scene, Workspace) or not scene.editable:
        raise ValueError("Usage limits require a writable workspace.")
    data = EMPTY
    if path is not None:
        source = Path(path)
        if not source.is_file():
            raise ValueError("Limits snapshot must be a regular file.")
        with source.open("rb") as stream:
            data = stream.read(262145)
        if not data or len(data) > 262144:
            raise ValueError("Empty or oversized limits snapshot.")
    stamp = int(time.time()) if now is None else now
    if type(stamp) is not int or not 0 <= stamp <= 4294967295:
        raise ValueError("Invalid limits clock.")
    clock = f"table limit_clock {{\nnow supplied\n{stamp} {int(path is not None)}\n}}\n".encode()
    return Display(scene, page=(HERE / "catalog.kn").read_bytes() + clock + data)


def unavailable(window, _account, request):
    # A file can describe readings. It never grants the ability to spend.
    return window.action(77, request, 9)


def tick(window):
    return window.action(78, int(time.time()))
