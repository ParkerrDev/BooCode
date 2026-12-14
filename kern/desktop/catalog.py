"""Transport project draft pages as Kern forms, separate from private editors."""
from dataclasses import dataclass
import subprocess

from host import Display, HERE, Workspace


@dataclass(frozen=True)
class Catalog:
    scene: Workspace
    project: int
    name: str = ""

    def __post_init__(self):
        if not self.scene.editable or self.project <= 0:
            raise ValueError("Choose a project in a writable workspace.")

    def request(self, operation, arg=None, body=b""):
        cmd = [HERE / "build/store", self.scene.directory]
        if operation == "search":
            cmd.append("catalog")
        else:
            cmd.extend(("drafts", str(self.project), operation))
        if arg is not None:
            cmd.append(str(arg))
        result = subprocess.run(cmd, input=body, capture_output=True, timeout=15)
        if result.returncode:
            raise ValueError(result.stderr.decode(errors="replace").strip() or "Could not load drafts.")
        return result.stdout

    def page(self, operation="list", arg=None, body=b""):
        data = self.request(operation, arg, body)
        if operation == "search":
            return Display(self.scene, page=(HERE / "catalog.kn").read_bytes() + data)
        # Kern escapes line breaks inside a field. Only split whole rows.
        # The renderer owns the cursor, version, selection and body parsing.
        prefix = b"table drafts {\nseq id body parallel\n"
        split = b"}\ntable undo {\n"
        records, end, undo = data.partition(split)
        if not records.startswith(prefix) or not end:
            raise ValueError("Invalid project draft page.")
        rows = records[len(prefix):].split(b"\n")[:-1]
        kept = bytearray()
        more = len(rows) == 16
        for row in rows:
            if len(kept) + len(row) > 393216 and kept:
                more = True
                break
            kept.extend(row + b"\n")
        older = int(operation == "list" and bool(arg))
        title = "".join(ch if ch.isprintable() else " " for ch in self.name[:96])
        title = title.replace("\\", "\\\\").replace('"', '\\"')
        state = (f'table shelf {{\nproject older more title\n'
                 f'{self.project} {older} {int(more)} "{title}"\n}}\n').encode()
        page = (HERE / "catalog.kn").read_bytes() + state + prefix + kept + split + undo
        return Display(self.scene, page=page)

    def change(self, window, action, *args):
        if action == "sent":
            return "search", 0
        if action == "search":
            return "search", args[0], window.record()[1]
        if action == "list":
            return ("list", *args)
        if action in ("undo", "forget"):
            return action, window.record(17)[0]
        if action == "remove":
            return action, window.record(args[0])[0]
        if action == "commit":
            return "edit", window.record(args[0])[0], window.record()[1]
        if action == "copy":
            return "save", None, window.record()[1]
        raise ValueError("Unknown draft command.")
