"""Transport a detached thread search and switch via the native pane transaction."""
from contextlib import ExitStack
from dataclasses import dataclass
from functools import partial
from struct import iter_unpack, unpack_from
import fcntl
import os
import weakref

from host import Display, HERE, NativePage, Workspace, page_bytes, editor_transfer, staged_change

CHANGED = "Search changed. Search again before opening a thread."


def mode(query):
    return "recent" if query is None else "lookup"


def results_page(scene, threads, query, retain=None):
    if not isinstance(scene, Workspace) or not scene.editable:
        raise ValueError("Search needs a writable workspace.")
    if not all(type(t) is int for t in threads) or (query is not None and type(query) is not bytes):
        raise ValueError("Invalid search request.")
    cmd = [HERE/"build/search", scene.directory, "results", mode(query), *map(str, threads)]
    return NativePage(cmd, "Cannot search threads.", b"table search {\n", query or b"", retain)


def request(scene, threads, query=None):
    return results_page(scene, threads, query).read()


def route(scene, args, data, handles=()):
    cmd = [HERE/"build/search", scene.directory, *map(str, args)]
    reply = page_bytes(cmd, "Cannot search threads.", data, handles=handles)
    if not reply.endswith(b"\n") or len(reply) > 192:
        raise ValueError(CHANGED)
    plan = tuple(map(int, reply.split()))
    if len(plan) == 2 and plan[0] == 29 and 1 <= plan[1] <= 4:
        return plan
    if 6 <= len(plan) <= 9 and plan[0] == 6:
        return plan
    raise ValueError(CHANGED)


class Cell:
    def __init__(self):
        self.fd = os.memfd_create("p3-editor", os.MFD_CLOEXEC | os.MFD_ALLOW_SEALING)
        weakref.finalize(self, os.close, self.fd)

    def seal(self):
        seals = fcntl.F_SEAL_WRITE | fcntl.F_SEAL_SHRINK | fcntl.F_SEAL_GROW | fcntl.F_SEAL_SEAL
        fcntl.fcntl(self.fd, fcntl.F_ADD_SEALS, seals)


@dataclass(frozen=True, repr=False)
class Parked:
    """One immutable directory, published only after the workspace commits."""
    cells: tuple[Cell, ...] = ()
    rows: bytes = b""
    dirty: bool = False

    def __bool__(self):
        return bool(self.rows)

    def stage(self, state, threads, slot, target, *, origin=0):
        spare = Cell()
        available = {cell.fd: cell for cell in (spare, *self.cells)}
        data = editor_transfer("switch", state, threads, self.rows, slot=slot, target=target,
                               count=len(self.cells), handles=tuple(available), origin=origin)
        if len(data) < 44:
            raise ValueError(CHANGED)
        count, dirty, skip, *order = unpack_from("<III4q", data)
        end = 44+20*count
        if count > 64 or dirty > 1 or skip not in (0, slot) or len(data) < end+48:
            raise ValueError(CHANGED)
        rows = data[44:end]
        spare.seal()
        try:
            cells = tuple(available[fd] for fd, in iter_unpack("<8xI8x", rows))
        except KeyError as error:
            raise ValueError(CHANGED) from error
        pending = Parked(cells, rows, bool(dirty))
        return data[end:], pending, order[:len(threads)], skip


class SearchPage(Display):
    def __init__(self, scene, source, args, query):
        self.source, self.args, self.query = source, args, query
        with ExitStack() as cleanup:
            def retain(fd, start):
                self.snapshot = cleanup.enter_context(open(f"/proc/self/fd/{fd}", "rb", buffering=0))
                self.start = start

            super().__init__(scene, page=results_page(scene, args[1:], query, retain))
            self._cleanup.enter_context(cleanup.pop_all())
        try:
            if self.window.tree[0].key != "workspace-search" or self.window.record()[1] != (query or b""):
                raise ValueError("Incorrect search snapshot.")
        except BaseException:
            self.close()
            raise


class Search:
    """One owner per workspace session. Serialize page and renderer access."""
    def __init__(self, scene):
        self.scene = scene
        self.parked = Parked()
        self.current = None

    def open(self, source):
        name, args = source.action(60)
        if name != "find" or len(args) < 2 or not 1 <= args[0] < len(args):
            raise ValueError("Open Search from a writable workspace.")
        return self.load(source, args, None)

    def load(self, source, args, query):
        # The caller captures the command or query on the UI thread.
        # The worker never reads the pipe that GTK is currently painting.
        page = SearchPage(self.scene, source, args, query)
        self.current = page
        return page

    def submit(self, page):
        if page is not self.current:
            raise ValueError(CHANGED)
        return self.load(page.source, page.args, page.window.record()[1])

    def close(self, page):
        if page is self.current:
            self.current = None
        page.close()

    def apply(self, page, source, args, recovery=None):
        """Return a replacement Display, or None after focusing a live pane."""
        return self.prepare(page, source, args, recovery)()

    def prepare(self, page, source, args, recovery=None, in_flight=None):
        """Validate the live page before dispatching work on the hidden workspace."""
        if (page is not self.current or source is not page.source or type(args) is not tuple
                or len(args) != 2 or not all(type(n) is int for n in args)
                or not 1 <= args[0] <= 500 or not 0 < args[1] < 2**63
                or source.action(60) != ("find", page.args)):
            raise ValueError(CHANGED)
        slot, *threads = page.args
        sending = bool(in_flight and in_flight(threads[slot-1]))
        action, pick = page.window.action(60, args[0], sending)
        if pick != args or action not in ("open-thread", "sending"):
            raise ValueError(CHANGED)
        if action == "sending":
            raise ValueError("Undo or stop the send before replacing this pane.")
        return partial(self._apply, page, source, pick, recovery)

    def _apply(self, page, source, pick, recovery):
        if page is not self.current:
            raise ValueError(CHANGED)
        page.snapshot.seek(page.start)
        fd = page.snapshot.fileno()
        args = ("pick", mode(page.query), page.args[0], *pick, fd, *page.args[1:])
        change = route(self.scene, args, page.query or b"", (fd,))
        if change[0] == 29:
            source.send(*change)
            self.current = None
            return None
        return self.switch(source.handover(), change, recovery)

    def linked(self, panes, url, thread):
        """Resolve a typed Markdown target against this store and current panes."""
        if not isinstance(self.scene, Workspace) or not self.scene.editable:
            raise ValueError("Open a writable workspace to follow a thread link.")
        name, args = panes
        if name != "find" or len(args) < 2 or not 1 <= args[0] < len(args):
            raise ValueError(CHANGED)
        return route(self.scene, ("link", args[0], thread, *args[1:]), url.encode())

    def switch(self, state, change, recovery):
        """Even an empty draft can have a redo history to park."""
        kind, slot, target, version, active, *threads = change
        if kind != 6 or version or slot != active or not 1 <= slot <= len(threads):
            raise ValueError(CHANGED)
        state, parked, order, skip = self.parked.stage(state, threads, slot, target)
        with ExitStack() as cleanup:
            with staged_change(self.scene, change) as preview:
                result = Display(self.scene, state=state, page=preview, recovery=recovery)
                cleanup.callback(result.close)
                try:
                    editor_transfer("compare", state, order, result.window.handover(), slot=skip if recovery is not None else 0)
                except ValueError as error:
                    raise ValueError("Search could not restore the editor.") from error
            cleanup.pop_all()
        self.parked = parked
        self.current = None
        return result
