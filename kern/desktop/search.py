"""Transport a detached thread search and switch via the native pane transaction."""
from contextlib import ExitStack
from functools import partial
from struct import pack, pack_into, unpack_from
import subprocess

from host import Display, HERE, Workspace, staged_change

CHANGED = "Search changed. Search again before opening a thread."


def request(scene, threads, query=None):
    if not isinstance(scene, Workspace) or not scene.editable:
        raise ValueError("Search needs a writable workspace.")
    if (not 1 <= len(threads) <= 4 or len(set(threads)) != len(threads)
            or not all(type(t) is int and 0 < t < 2**63 for t in threads)):
        raise ValueError("Invalid search panes.")
    if query is not None and (type(query) is not bytes or len(query) > 512):
        raise ValueError("Shorten the search to 512 bytes.")
    cmd = [HERE/"build/search", scene.directory, "search", "30" if query is None else "500",
           *map(str, threads)]
    result = subprocess.run(cmd, input=query or b"", capture_output=True, timeout=15)
    if result.returncode:
        raise ValueError(result.stderr.decode(errors="replace").strip() or "Cannot search threads.")
    if len(result.stdout) > 786432 or not result.stdout.startswith(b"table search {\n"):
        raise ValueError("Invalid thread results.")
    return result.stdout


def split_state(state, threads):
    # Preserve each native block verbatim, including the typing group,
    # directed selection, visual affinity and the entire redo tail.
    if not 48 <= len(state) <= 262296 + 4208744:
        raise ValueError("Invalid editor state.")
    end, count = unpack_from("<II", state)
    if count != len(threads) or not 40 <= end <= min(len(state)-8, 262296):
        raise ValueError(CHANGED)
    size, histories = unpack_from("<II", state, end)
    if size + end != len(state) or histories != count:
        raise ValueError(CHANGED)
    at, history = 40, end+8
    parts = {}
    for thread in threads:
        if (at+28 > end or history+24 > len(state) or unpack_from("<q", state, at)[0] != thread
                or unpack_from("<q", state, history)[0] != thread):
            raise ValueError(CHANGED)
        following = at+28+unpack_from("<I", state, at+24)[0]
        stop = history+24+unpack_from("<I", state, history+20)[0]
        if following > end or stop > len(state):
            raise ValueError(CHANGED)
        parts[thread] = state[at:following], state[history:stop]
        at, history = following, stop
    if at != end or history != len(state):
        raise ValueError(CHANGED)
    return parts


def switch_state(state, threads, slot, target, parked):
    parts = split_state(state, threads)
    origin = threads[slot-1]
    if unpack_from("<q", state, 32)[0] != origin or target in parts or not 0 < target < 2**63:
        raise ValueError(CHANGED)
    remaining = {k: v for k, v in parked.items() if k not in parts}
    incoming = remaining.pop(target, (pack("<qQIII", target, 0, 0, 0, 0), pack("<qIIII", target, 0, 0, 0, 0)))
    draft, history = parts[origin]
    if len(draft) > 28 or len(history) > 24:
        if len(remaining) >= 64:
            raise ValueError("Finish a draft before opening another thread.")
        remaining[origin] = draft, history
    parts[origin] = incoming
    prefix = bytearray(state[:40])
    pack_into("<q", prefix, 32, target)
    prefix.extend(b"".join(d for d, _ in parts.values()))
    edits = b"".join(h for _, h in parts.values())
    if len(prefix) > 40 + len(threads)*28 + 262144:
        raise ValueError("The open drafts would exceed 256 KiB.")
    pack_into("<I", prefix, 0, len(prefix))
    return bytes(prefix) + pack("<II", 8+len(edits), len(threads)) + edits, remaining


class SearchPage(Display):
    def __init__(self, scene, source, args, query):
        self.source, self.args, self.query = source, args, query
        self.data = request(scene, args[1:], query)
        super().__init__(scene, page=(HERE/"catalog.kn").read_bytes() + self.data)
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
        self.parked = {}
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
                or source.action(60) != ("find", page.args)
                or page.window.record()[1] != (page.query or b"")
                or page.window.action(60, args[0]) != ("open-thread", args)):
            raise ValueError(CHANGED)
        slot, threads = page.args[0], page.args[1:]
        _, target = args
        if target not in threads and in_flight and in_flight(threads[slot-1]):
            raise ValueError("Undo or stop the send before replacing this pane.")
        return partial(self._apply, page, source, threads, slot, target, recovery)

    def _apply(self, page, source, threads, slot, target, recovery):
        if page is not self.current or request(self.scene, threads, page.query) != page.data:
            raise ValueError(CHANGED)
        if target in threads:
            source.send(29, threads.index(target)+1)
            self.current = None
            return None
        return self.switch(source.handover(), (6, slot, target, 0, slot, *threads), recovery)

    def switch(self, state, change, recovery):
        """A sidebar click returning to a parked thread needs its history too."""
        kind, slot, target, version, active, *threads = change
        if kind != 6 or version or slot != active or not 1 <= slot <= len(threads):
            raise ValueError(CHANGED)
        state, parked = switch_state(state, threads, slot, target, self.parked)
        with ExitStack() as cleanup:
            with staged_change(self.scene, change) as preview:
                result = Display(self.scene, state=state, page=preview, recovery=recovery)
                cleanup.callback(result.close)
                order = list(threads)
                order[slot-1] = target
                actual = split_state(result.window.handover(), order)
                expected = split_state(state, order)
                for thread in order:
                    if thread == target and target not in self.parked and recovery is not None:
                        continue
                    if actual[thread] != expected[thread]:
                        raise ValueError("Search could not restore the editor.")
            cleanup.pop_all()
        self.parked = parked
        self.current = None
        return result
