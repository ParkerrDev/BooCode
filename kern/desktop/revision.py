"""Bind the detached message editor to one version and one pane order."""
from dataclasses import dataclass

from host import Display, HERE, NativePage, Workspace


@dataclass(frozen=True)
class Revision:
    scene: Workspace
    target: tuple

    def __post_init__(self):
        if not self.scene.editable:
            raise ValueError("Invalid message selection.")

    def page(self, depth=0):
        cmd = [HERE / "build/store", self.scene.directory, "revision-page", str(depth), *map(str, self.target)]
        return Display(self.scene, page=NativePage(cmd, "Cannot open message.", b"table revision {\n"))

    def change(self, window, kind):
        if window.scene != self.scene:
            raise ValueError("The workspace changed. Reopen the message.")
        window.request(116, kind, 0, 0, " ".join(map(str, self.target)))
        mode, body = window.read_record(262144)
        if mode not in ("edit", "history"):
            raise ValueError("The message editor changed. Reopen the message.")
        return (kind, *self.target), body if mode == "edit" else None
