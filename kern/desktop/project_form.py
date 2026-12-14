"""Transport for a detached native project form and its staged workspace."""
from contextlib import ExitStack, contextmanager
from dataclasses import dataclass
import struct
import subprocess

from host import Display, HERE, Workspace, deadline


def check_format(scene):
    """Check existing files before diagnosis, private recovery or GTK startup."""
    result = subprocess.run([HERE / "build/projects", scene.directory, "check-format"],
                            input=b"", capture_output=True, timeout=15)
    if result.returncode or result.stdout or result.stderr:
        raise ValueError(result.stderr.decode(errors="replace").strip()
                         or "Could not verify the workspace format.")


def fields(window):
    if window.tree[0].key != "new-project":
        raise ValueError("Expected the local project form.")
    values = {node.key: node.text.encode() for node in window.tree if node.role == 5}
    name, paths = values["pane-1/prompt"], values["pane-2/prompt"]
    if len(name) > 128 or len(paths) > 131072:
        raise ValueError("Use up to 128 bytes for the name and 128 KiB for folders.")
    return struct.pack("<II", len(name), len(paths)) + name + paths


def handover_matches(state, threads):
    # Refuse a detached form's editors or a different workspace snapshot.
    if type(state) is not bytes or len(state) < 40:
        return False
    end, count = struct.unpack_from("<II", state)
    if not 40 <= end <= min(len(state), 262296) or count != len(threads):
        return False
    at = 40
    for thread in threads:
        if at + 28 > end or struct.unpack_from("<q", state, at)[0] != thread:
            return False
        at += 28 + struct.unpack_from("<I", state, at + 24)[0]
    return at == end


def failure(task):
    return ValueError(task.stderr.read().decode(errors="replace").strip()
                      or "Opening interrupted. Reload to check the workspace.")


@contextmanager
def staged(directory, threads, request):
    if type(request) is not bytes or len(request) < 8:
        raise ValueError("Invalid project fields.")
    title, paths = struct.unpack_from("<II", request)
    if title > 128 or paths > 131072 or len(request) != 8 + title + paths:
        raise ValueError("Invalid project fields.")
    command = ["init"] if threads is None else ["open", *map(str, threads)]
    args = [HERE / "build/projects", directory, *command]
    with subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as task, deadline(task):
        try:
            task.stdin.write(request)
            task.stdin.flush()
            prefix = task.stdout.read(4)
            if len(prefix) != 4:
                raise failure(task)
            size = int.from_bytes(prefix, "little")
            if not 0 < size < 1048576:
                raise ValueError("Invalid project preview.")
            preview = task.stdout.read(size)
            if len(preview) != size:
                raise ValueError("Incomplete project preview.")
            yield preview
            task.stdin.write(b"\1")
            task.stdin.flush()
            if task.wait(timeout=15):
                raise failure(task)
        finally:
            if task.poll() is None:
                task.kill()


class ProjectPage(Display):
    def __init__(self, form):
        self.form = form
        super().__init__(form.scene, page=(HERE / "project_form.kn").read_bytes())


@dataclass(frozen=True)
class ProjectForm:
    scene: Workspace
    threads: tuple | None

    def __post_init__(self):
        if not isinstance(self.scene, Workspace) or not self.scene.editable:
            raise ValueError("This snapshot is read-only.")
        if self.threads is None:
            target = self.scene.directory
            if not target.is_absolute() or not target.parent.is_dir():
                raise ValueError("Choose a new workspace under an existing directory.")
            if target.is_symlink() or target.exists():
                raise ValueError("Workspace path already exists. To reopen a store, use --workspace.")
        elif not 1 <= len(self.threads) <= 3 or any(t <= 0 for t in self.threads):
            raise ValueError("Choose a workspace with room for another pane.")

    def page(self):
        return ProjectPage(self)

    def submit(self, state, request):
        if self.threads is None:
            if state is not None:
                raise ValueError("A new workspace cannot inherit a different window.")
        elif not handover_matches(state, self.threads):
            raise ValueError("Workspace changed. Reopen the project form.")
        with ExitStack() as cleanup:
            with staged(self.scene.directory, self.threads, request) as preview:
                replacement = Display(self.scene, state=state, page=preview)
                cleanup.callback(replacement.close)
            cleanup.pop_all()
            return replacement
