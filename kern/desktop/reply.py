"""Read-only workspace validation between a Reply click and the private edit."""
from dataclasses import dataclass, field
import subprocess

from host import HERE, Workspace, scene_file

CHANGED = "The response changed. Reopen the conversation."
LIMIT = "Shorten the draft before adding a quotation."


@dataclass
class Reply:
    scene: Workspace
    frame: list = field(repr=False)
    ticket: int
    target: tuple
    body: bytes = field(repr=False)
    checked: bool = field(default=False, init=False)

    @classmethod
    def pick(cls, scene, window, x, y):
        """On the input thread, bind a pending click to this frame."""
        if not isinstance(scene, Workspace) or not scene.editable or x < 0 or y < 0:
            return None
        name, args = window.action(40, int(x), int(y))
        if name == "pass":
            return None
        if name != "reply" or len(args) != 6:
            raise ValueError(CHANGED)
        ticket, slot, thread, message, version, row = args
        return cls(scene, window.tree, ticket, (slot, thread, message, version), window.record(row)[1])

    def check(self):
        """On the worker, compare against a fresh locked native desktop-view."""
        self.checked = False
        with scene_file(self.scene) as (path, handles):
            command = [HERE/"build/desktop", path, "--reply-source", *map(str, self.target)]
            result = subprocess.run(command, stdin=subprocess.DEVNULL, capture_output=True,
                                    pass_fds=handles, timeout=15)
        if result.returncode or result.stdout != self.body:
            raise ValueError(CHANGED)
        self.checked = True

    def cancel(self, window):
        self.checked = False
        if window.tree is self.frame:
            window.action(41, self.ticket)

    def apply(self, window):
        """Back on the input thread. Only success needs a draft autosave."""
        if not self.checked or window.tree is not self.frame:
            raise ValueError(CHANGED)
        self.checked = False
        window.send(40, self.ticket)
        name, args = window.action(19)
        if (name, args) == ("warning", (6,)):
            raise ValueError(LIMIT)
        if (name, args) != ("warning", (0,)):
            raise ValueError(CHANGED)
