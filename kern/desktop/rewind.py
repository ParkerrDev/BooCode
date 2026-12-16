"""Review a completed turn in a detached renderer, then publish one checked frame."""
from contextlib import ExitStack, contextmanager
from struct import pack, pack_into
import subprocess

from host import Display, HERE, Workspace, deadline, editor_transfer
from search import switch_state

CHANGED = "Rewind changed. Review the latest turn again."
INTERRUPTED = "Rewind interrupted. Reload to check the workspace."


def command(scene, verb, args):
    if not isinstance(scene, Workspace) or not scene.editable:
        raise ValueError("Rewind needs a writable workspace.")
    if (type(args) is not tuple or not 6 <= len(args) <= 9
            or not all(type(v) is int and 0 <= v < 2**63 for v in args)
            or not 1 <= args[0] <= len(args)-5 or not 0 < args[1] < args[3]
            or min(args[5:]) < 1 or len(set(args[5:])) != len(args)-5):
        raise ValueError(CHANGED)
    return [HERE/"build/rewind", scene.directory, verb, *map(str, args)]


def review(scene, args):
    result = subprocess.run(command(scene, "review", args), input=b"", capture_output=True, timeout=15)
    if result.returncode:
        raise ValueError(result.stderr.decode(errors="replace").strip() or CHANGED)
    if not result.stdout.startswith(b"table rewind {\n") or len(result.stdout) > 790528:
        raise ValueError("Invalid rewind review.")
    return result.stdout


@contextmanager
def staged(scene, args, proof):
    if type(proof) is not bytes or not 0 < len(proof) <= 790528:
        raise ValueError(CHANGED)
    cmd = command(scene, "confirm", args)
    with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as task, deadline(task):
        try:
            task.stdin.write(pack("<I", len(proof)) + proof)
            task.stdin.flush()
            header = task.stdout.read(4)
            if len(header) != 4:
                raise ValueError(task.stderr.read().decode(errors="replace").strip() or CHANGED)
            size = int.from_bytes(header, "little")
            if not 0 < size < 1048576:
                raise ValueError("Invalid rewind preview.")
            preview = task.stdout.read(size)
            if len(preview) != size:
                raise ValueError("Incomplete rewind preview.")
            yield preview
            try:
                task.stdin.write(b"\1")
                task.stdin.flush()
                if task.wait(timeout=15):
                    raise ValueError(INTERRUPTED)
            except (OSError, subprocess.TimeoutExpired) as error:
                raise ValueError(INTERRUPTED) from error
        finally:
            if task.poll() is None:
                task.kill()


class RewindPage(Display):
    def __init__(self, scene, source, args):
        self.source, self.args = source, args
        self.proof = review(scene, args)
        super().__init__(scene, page=(HERE/"catalog.kn").read_bytes() + self.proof)
        try:
            name, self.target = self.window.action(71)
            if (self.window.tree[0].key != "rewind-review" or name != "review"
                    or len(self.target) != 4 or self.target[0] != args[4+args[0]]
                    or self.target[2] != args[1] or self.target[1] <= max(args[5:])):
                raise ValueError(CHANGED)
        except BaseException:
            self.close()
            raise


class Rewind:
    """Share one Search owner so the original editor can be reopened verbatim."""
    def __init__(self, search):
        self.search = search
        self.scene = search.scene
        self.current = None

    def open(self, source, args=None):
        if self.current is not None:
            raise ValueError("Close the current review first.")
        if args is None:
            name, args = source.action(71)
            if name != "rewind":
                raise ValueError("Select a thread with a saved final text reply.")
        command(self.scene, "review", args)
        if source.action(71, args[0]) != ("rewind", args):
            raise ValueError(CHANGED)
        self.current = RewindPage(self.scene, source, args)
        return self.current

    def close(self, page):
        if page is self.current:
            self.current = None
        page.close()

    def confirm(self, page, source, target, recovery=None):
        if page is not self.current or page is None or source is not page.source:
            raise ValueError(CHANGED)
        if (type(target) is not tuple or not all(type(n) is int for n in target)
                or target != page.target or page.window.action(74) != ("confirm-rewind", target)
                or source.action(71, page.args[0]) != ("rewind", page.args)):
            raise ValueError(CHANGED)
        self.current = None
        slot, threads = page.args[0], page.args[5:]
        origin, branch, _, _ = target
        if branch in self.search.parked:
            raise ValueError(CHANGED)
        # A click can target an inactive pane. Activate it only in the copy.
        state = bytearray(source.handover())
        pack_into("<q", state, 32, origin)
        moved, parked = switch_state(bytes(state), threads, slot, branch, self.search.parked)
        order = list(threads)
        order[slot-1] = branch
        measured = source.measured_rows()
        with ExitStack() as cleanup:
            with staged(self.scene, page.args, page.proof) as preview:
                result = Display(self.scene, state=moved, page=preview, recovery=recovery, measured=measured)
                cleanup.callback(result.close)
                w = result.window
                if w.tree[0].key != "workspace" or w.active != slot:
                    raise ValueError("Rewind could not restore the open editors.")
                try:
                    editor_transfer("compare", moved, order, w.handover())
                except ValueError as error:
                    raise ValueError("Rewind could not restore the open editors.") from error
            cleanup.pop_all()
        self.search.parked = parked
        return result
