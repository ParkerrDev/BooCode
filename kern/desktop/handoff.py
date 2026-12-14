"""Transport an interrupted provider handoff between two locked native stores."""
from contextlib import contextmanager, ExitStack
from dataclasses import dataclass, replace
import subprocess

from delivery_editor import editors
from host import Display, deadline
from recovery import line, status


@dataclass(frozen=True)
class Offer:
    revision: int
    project: int
    origin: int
    dest: int
    cut: int
    context: int
    choice: int
    size: int
    provider: str
    pane: int
    threads: tuple[int, ...]


def stage(session, editor, origin, cut, context, version, provider):
    """The branch writer is still waiting for acknowledgement."""
    text = editor.text.encode()
    name = provider.encode()
    request = (f"{editor.thread} {cut} {context} {version + 1} {len(name)}\n".encode() + name +
               f"{editor.project} {origin} {editor.parent} {editor.pane} ".encode() +
               f"{editor.anchor} {editor.caret} {len(text)}\n".encode() + text)
    with session.request("handoff", request) as task:
        revision, _ = status(task, b"ok")
        if revision != session.revision:
            raise ValueError("The original draft changed during handoff.")


def pending(session, snapshot, *, advisory=False):
    if session is None or not session.revision:
        return None
    with session.request("probe" if advisory else "pending") as task:
        kind, *args = line(task)
        values = tuple(map(int, args))
        if kind == b"none" and values == (session.revision, 0):
            return None
        if kind != b"handoff" or len(values) != 9 or values[0] != session.revision:
            raise ValueError("Unexpected private handoff record.")
        rev, project, origin, dest, cut, context, choice, size, n = values
        if (min(project, origin, dest, cut, choice) < 1 or context < 0 or
                origin == dest or not 1 <= size <= 262144 or not 1 <= n <= 48):
            raise ValueError("Invalid private handoff record.")
        name = task.stdout.read(n)
        if len(name) != n or b"\0" in name:
            raise ValueError("Incomplete handoff name.")
        provider = name.decode()
    panes = editors(snapshot)
    for e in panes:
        if (e.project, e.thread, e.parent) == (project, dest, 0) and not e.text and size <= e.space:
            return Offer(rev, project, origin, dest, cut, context, choice, size, provider,
                         e.pane, tuple(p.thread for p in panes))
    return None


@contextmanager
def verified(tool, scene, session, offer):
    """Keep the shared read lock through publication of the private copy."""
    args = (offer.dest, offer.project, offer.provider, offer.origin, offer.cut, offer.context,
            offer.choice, session.args[1], offer.pane, *offer.threads)
    command = [tool, scene.directory, "picker-handoff", *map(str, args)]
    with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as task, deadline(task):
        try:
            if task.stdout.read(2) != b"ok":
                raise ValueError("This handoff changed. Reopen the provider list.")
            yield
            task.stdin.write(b"\1")
            task.stdin.flush()
            if task.wait(timeout=15):
                raise ValueError("The handoff check stopped. Reopen this private session.")
        finally:
            if task.poll() is None:
                task.kill()


def available(tool, scene, session, snapshot):
    offer = pending(session, snapshot, advisory=True)
    if offer:
        try:
            with verified(tool, scene, session, offer):
                return offer
        except ValueError:
            # A saved intention alone never establishes a committed branch.
            return None
    return None


def original(session, offer, target):
    request = f"1\n{offer.project} {offer.origin} 0 1 0 0 0\n".encode()
    with session.request("match", request) as task:
        if status(task, b"rows") != (offer.revision, 1):
            raise ValueError("The original draft is no longer available.")
        p, t, parent, pane, a, c, size = map(int, line(task))
        if (p, t, parent, pane, size) != (offer.project, offer.origin, 0, 1, offer.size):
            raise ValueError("The original draft changed.")
        data = task.stdout.read(size)
        if len(data) != size or not 0 <= min(a, c) <= max(a, c) <= size:
            raise ValueError("Incomplete private draft.")
        return replace(target, anchor=a, caret=c, text=data.decode())


def copy_draft(tool, scene, session, offer, state, snapshot):
    if offer is None or pending(session, snapshot) != offer:
        raise ValueError("The private draft changed. Reopen the provider list.")
    before = editors(snapshot)
    target = before[offer.pane - 1]
    with ExitStack() as cleanup:
        with verified(tool, scene, session, offer):
            copied = original(session, offer, target)
            replacement = Display(scene, state)
            cleanup.callback(replacement.close)
            w = replacement.window
            if w.editors() != snapshot:
                raise ValueError("The destination pane changed.")
            w.send(31, copied.pane, copied.anchor, copied.caret, copied.text)
            w.send(29, copied.pane)
            after = w.editors()
            if editors(after) != tuple(copied if e == target else e for e in before):
                raise ValueError("The editor could not preserve the draft.")
            session.save(after)
        cleanup.pop_all()
        return replacement
