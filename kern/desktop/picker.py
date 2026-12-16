"""Transport the native picker snapshot and acknowledge only a working replacement."""
from contextlib import ExitStack, contextmanager
import struct
import subprocess

import handoff
from delivery_editor import editors
from host import Display, HERE, Workspace, deadline

TOOL = HERE / "build/picker"


def provider(octets):
    if not 1 <= len(octets) <= 48 or any(type(x) is not int or not 0 < x <= 255 for x in octets):
        raise ValueError("Invalid provider name.")
    return bytes(octets).decode()


def failure(reason):
    text = reason.decode(errors="replace").strip()
    if text.startswith(("Provider changed", "Selection changed", "No enabled profile")):
        return ValueError("This choice changed elsewhere. Reload the provider list before choosing again.")
    return ValueError(text or "Provider change interrupted. Reload the workspace to check the result.")


@contextmanager
def staged(directory, args, session=None):
    if session is None:
        cmd = [TOOL, directory, "picker-assign", *map(str, args)]
    else:
        cmd = [TOOL, directory, "picker-assign-private", *map(str, args), session.args[1]]
    with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as task, deadline(task):
        try:
            header = task.stdout.read(12)
            if len(header) != 12:
                raise failure(task.stderr.read())
            dest, size = struct.unpack("<qI", header)
            if dest < 1 or not 0 < size < 1048576:
                raise ValueError("Invalid provider preview.")
            preview = task.stdout.read(size)
            if len(preview) != size:
                raise ValueError("Incomplete provider preview.")
            yield dest, preview
            task.stdin.write(b"\1")
            task.stdin.flush()
            if task.wait(timeout=15):
                raise failure(task.stderr.read())
        finally:
            if task.poll() is None:
                task.kill()


def redirect(state, threads, origin, dest):
    """Rekey one editor and its undo block together, leaving private bytes in memory."""
    if type(state) is not bytes or not 48 <= len(state) <= 262296 + 4208744:
        raise ValueError("Missing workspace editor state.")
    result = bytearray(state)
    end, count = struct.unpack_from("<II", state)
    if count != len(threads) or not 40 <= end <= min(len(state) - 8, 262296):
        raise ValueError("Workspace changed. Reopen the picker.")
    size, histories = struct.unpack_from("<II", state, end)
    if histories != count or size + end != len(state) or (dest != origin and dest in threads):
        raise ValueError("Unexpected picker history.")
    at, history = 40, end + 8
    for thread in threads:
        if (at + 28 > end or history + 24 > len(state) or
                struct.unpack_from("<q", state, at)[0] != thread or
                struct.unpack_from("<q", state, history)[0] != thread):
            raise ValueError("Workspace changed. Reopen the picker.")
        if thread == origin:
            struct.pack_into("<q", result, at, dest)
            struct.pack_into("<q", result, history, dest)
        at += 28 + struct.unpack_from("<I", state, at + 24)[0]
        history += 24 + struct.unpack_from("<I", state, history + 20)[0]
    if at != end or history != len(state):
        raise ValueError("Invalid picker history size.")
    struct.pack_into("<q", result, 32, dest)
    return bytes(result)


def recovery_hint(scene, session, snapshot):
    offer = handoff.available(TOOL, scene, session, snapshot)
    if offer:
        return f"Private draft available. In pane {offer.pane}, press Ctrl+M to copy it."
    return None


class Picker(Display):
    def __init__(self, scene, args, session=None, snapshot=None):
        if not isinstance(scene, Workspace) or not scene.editable:
            raise ValueError("Choose a saved writable workspace.")
        self.scene, self.args = scene, args
        self.slot, self.project, count, *data = args
        self.threads = tuple(data[:count])
        if (not 1 <= self.slot <= count <= 4 or len(set(self.threads)) != count or
                not all(type(i) is int and 0 < i < 2**63 for i in (self.project, *self.threads))):
            raise ValueError("Invalid picker pane.")
        self.thread = self.threads[self.slot - 1]
        self.current = provider(data[count:])
        cmd = [TOOL, scene.directory, "picker-view", str(self.thread), str(self.project), self.current]
        result = subprocess.run(cmd, input=b"", capture_output=True, timeout=15)
        if result.returncode:
            raise failure(result.stderr)
        if len(result.stdout) > 32768 or not result.stdout.startswith(b"table picker {\n"):
            raise ValueError("Invalid picker snapshot.")
        self.offer = None
        self.warning = None
        page = (HERE / "catalog.kn").read_bytes() + result.stdout
        if session is not None and snapshot is not None:
            try:
                offer = handoff.available(TOOL, scene, session, snapshot)
            except (OSError, ValueError, subprocess.SubprocessError) as error:
                self.warning = f"Could not check for an interrupted handoff. {error}"
            else:
                if offer and (offer.pane, offer.threads, offer.provider) == (self.slot, self.threads, self.current):
                    self.offer = offer
                    page += f"table private_handoff {{\norigin\n{offer.origin}\n}}\n".encode()
        super().__init__(scene, page=page)
        if self.window.tree[0].key != "provider-picker":
            self.close()
            raise ValueError("Missing provider picker.")

    def recover(self, state, snapshot, session, args):
        if not self.offer or args != (self.offer.origin, self.thread):
            raise ValueError("Review the private draft again.")
        return handoff.copy_draft(TOOL, self.scene, session, self.offer, state, snapshot)

    def apply(self, state, args, session=None):
        version, profile, action, last, revision, next_version, mode, *fields = args
        counts, octets = fields[:5], fields[5:]
        if (type(action) is not int or action not in (1, 2, 3) or
                type(mode) is not int or not 0 <= mode <= 9 or
                type(profile) is not int or not -1 <= profile < 2**63 or
                len(counts) != 5 or not all(type(i) is int and 0 <= i < 2**63 for i in counts) or
                not all(type(i) is int and 0 <= i < 2**63 for i in (version, last, revision, next_version))):
            raise ValueError("Invalid provider choice.")
        request = (self.thread, self.project, version, self.current, profile, action, last,
                   revision, provider(octets), next_version, mode, *counts, *self.threads)
        with ExitStack() as cleanup:
            with staged(self.scene.directory, request, session) as (dest, preview):
                if (action == 2) != (dest != self.thread):
                    raise ValueError("Unexpected provider destination.")
                moved = redirect(state, self.threads, self.thread, dest)
                replacement = Display(self.scene, state=moved, page=preview)
                cleanup.callback(replacement.close)
                # Geometry and focus can change. Every draft, directed selection,
                # scroll offset and undo step must still match before acceptance.
                if replacement.window.handover()[40:] != moved[40:]:
                    raise ValueError("The replacement changed the open editors.")
                if action == 2 and session is not None:
                    target = editors(replacement.window.editors())[self.slot - 1]
                    if target.thread != dest or target.project != self.project:
                        raise ValueError("The destination editor changed.")
                    handoff.stage(session, target, self.thread, last, revision, version, provider(octets))
            cleanup.pop_all()
            return replacement
