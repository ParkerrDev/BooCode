"""Bind the detached message editor to one version and one pane order."""
from dataclasses import dataclass
import subprocess

from host import Display, HERE, Workspace


@dataclass(frozen=True)
class Revision:
    scene: Workspace
    target: tuple

    def __post_init__(self):
        slot, message, version, active, *order = self.target
        if (not self.scene.editable or not 1 <= slot <= len(order) <= 4
                or not 1 <= active <= len(order) or message <= 0 or version < 0):
            raise ValueError("Invalid message selection.")

    def page(self, depth=0):
        slot, message, version, _, *order = self.target
        cmd = [HERE / "build/store", self.scene.directory, "revision",
               str(order[slot - 1]), str(message), str(version), str(depth)]
        result = subprocess.run(cmd, stdin=subprocess.DEVNULL, capture_output=True, timeout=15)
        if result.returncode:
            raise ValueError(result.stderr.decode(errors="replace").strip() or "Cannot open message.")
        return Display(self.scene, page=(HERE / "catalog.kn").read_bytes() + result.stdout)

    def change(self, window, kind):
        if kind not in (7, 8, 9, 10):
            raise ValueError("Unknown message edit.")
        return (kind, *self.target), window.record()[1] if kind in (7, 10) else None
