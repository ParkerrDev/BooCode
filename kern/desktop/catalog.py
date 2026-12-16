"""Transport project draft pages as Kern forms, separate from private editors."""
from dataclasses import dataclass

from host import Display, HERE, NativePage, Workspace


@dataclass(frozen=True)
class Catalog:
    scene: Workspace
    project: int
    name: str = ""

    def __post_init__(self):
        if not self.scene.editable or self.project <= 0:
            raise ValueError("Choose a project in a writable workspace.")

    def _page(self, operation, arg, body):
        cmd = [HERE / "build/store", self.scene.directory]
        if operation == "search":
            cmd.append("catalog")
        else:
            cmd.extend(("draft-page", str(self.project), operation))
            title = "".join(ch if ch.isprintable() else " " for ch in self.name[:96])
            body = body + b"\0" + title.encode()
        if arg is not None:
            cmd.append(str(arg))
        prefix = b"table drafts {" if operation == "search" else b"table shelf {"
        return NativePage(cmd, "Could not load drafts.", prefix, body)

    def request(self, operation, arg=None, body=b""):
        return self._page(operation, arg, body).read()

    def page(self, operation="list", arg=None, body=b""):
        return Display(self.scene, page=self._page(operation, arg, body))

    def change(self, window, action, arg=-1):
        window.request(112, 0, self.project & 0xffffffff, self.project >> 32, f"{action} {arg}")
        command, body = window.read_record(131072)
        if command.startswith("!"):
            raise ValueError(command[1:])
        operation, _, target = command.partition(" ")
        return operation, target or None, body
