"""Transport an interrupted provider handoff between two locked native stores."""
from contextlib import contextmanager, ExitStack
from dataclasses import dataclass
import struct
import subprocess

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


def stage(session, snapshot, project, origin, dest, pane, cut, context, version, provider):
    """The branch writer is still waiting for acknowledgement."""
    name = provider.encode()
    request = (f"{dest} {cut} {context} {version + 1} {len(name)} "
               f"{project} {origin} {pane} {len(snapshot)}\n").encode() + name + snapshot
    with session.request("handoff", request) as task:
        revision, _ = status(task, b"ok")
        if revision != session.revision:
            raise ValueError("The original draft changed during handoff.")


def pending(session, snapshot, *, advisory=False):
    if session is None or not session.revision:
        return None
    offer, _ = query_offer(session, snapshot, "probe" if advisory else "pending")
    return offer


def query_offer(session, snapshot, verb, pane=None):
    """A copy includes one binary editor in the same reply as its offer."""
    block = None
    request = ("" if pane is None else f"{pane} ") + f"{len(snapshot)}\n"
    with session.request(verb, request.encode()) as task:
        kind, *args = line(task)
        if kind == b"none" and tuple(map(int, args)) == (session.revision, 0):
            return None, None
        if kind != b"panes" or tuple(map(int, args)) != (session.revision, len(snapshot)):
            raise ValueError("Unexpected handoff snapshot request.")
        task.stdin.write(snapshot)
        task.stdin.flush()
        kind, *args = line(task)
        values = tuple(map(int, args))
        if kind == b"none" and values == (session.revision, 0):
            return None, None
        if kind != b"handoff" or not 11 <= len(values) <= 14 or values[0] != session.revision:
            raise ValueError("Unexpected private handoff record.")
        rev, project, origin, dest, cut, context, choice, size, n, slot, *threads = values
        if (min(project, origin, dest, cut, choice) < 1 or context < 0 or
                not 1 <= slot <= len(threads) or threads[slot-1] != dest or
                (pane is not None and slot != pane) or origin == dest or
                not 1 <= size <= 262144 or not 1 <= n <= 48):
            raise ValueError("Invalid private handoff record.")
        name = task.stdout.read(n)
        if len(name) != n or b"\0" in name:
            raise ValueError("Incomplete handoff name.")
        provider = name.decode()
        if pane is not None:
            if status(task, b"editors") != (rev, size + 40):
                raise ValueError("The private draft changed.")
            block = task.stdout.read(size + 40)
            if (len(block) != size + 40 or struct.unpack_from("<3qI", block) != (project, dest, 0, pane)
                    or struct.unpack_from("<I", block, 36)[0] != size):
                raise ValueError("Invalid private draft block.")
    return Offer(rev, project, origin, dest, cut, context, choice, size, provider, slot, tuple(threads)), block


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


def copy_draft(tool, scene, session, offer, state, snapshot):
    if offer is None or session is None or session.revision != offer.revision:
        raise ValueError("The private draft changed. Reopen the provider list.")
    with ExitStack() as cleanup:
        with verified(tool, scene, session, offer):
            current, block = query_offer(session, snapshot, "copy-offer", offer.pane)
            if current != offer:
                raise ValueError("The private draft changed. Reopen the provider list.")
            replacement = Display(scene, state)
            cleanup.callback(replacement.close)
            w = replacement.window
            if w.editors() != snapshot:
                raise ValueError("The destination pane changed.")
            w.restore_editors(block)
            w.send(29, offer.pane)
            session.save(w.editors())
        cleanup.pop_all()
        return replacement
