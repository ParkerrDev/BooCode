"""Carry native launch choices between a writable renderer and the locked store."""
from dataclasses import dataclass
import subprocess

from host import Display, HERE, Workspace


COMMAND = {1: "claude", 2: "codex"}
MODE = {0: "default", 1: "lean"}


@dataclass(frozen=True)
class Harness:
    scene: Workspace

    def __post_init__(self):
        if not isinstance(self.scene, Workspace) or not self.scene.editable:
            raise ValueError("Open a writable workspace to choose a launch.")

    def _request(self, *args):
        cmd = [HERE / "build/store", self.scene.directory, "harness", *args]
        result = subprocess.run(cmd, input=b"", capture_output=True, timeout=15)
        if result.returncode:
            reason = result.stderr.decode(errors="replace").strip()
            if reason == "store: harness setting changed":
                raise ValueError("The launch changed elsewhere. Reload with Ctrl+R before choosing again.")
            raise ValueError(reason or "Could not read launch settings.")
        return result.stdout

    def page(self):
        choices = self._request()
        if len(choices) > 128 or not choices.startswith(b"command lean\n"):
            raise ValueError("Invalid launch settings.")
        return Display(self.scene, page=(HERE / "catalog.kn").read_bytes() +
                       b"table harness {\n" + choices + b"}\n")

    def apply(self, state, args, recovery=None):
        if len(args) not in (3, 6) or not all(type(x) is int for x in args):
            raise ValueError("Invalid launch change.")
        key, expected, mode, *target = args
        if key not in COMMAND or expected not in MODE or mode not in MODE:
            raise ValueError("Invalid launch choice.")
        if target and (min(target[:2]) < 1 or target[2] < 0):
            raise ValueError("Invalid reply target.")
        self._request(COMMAND[key], MODE[mode], MODE[expected], *map(str, target))
        try:
            return Display(self.scene, state, recovery=recovery)
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            raise ValueError(f"Launch saved. Reload the workspace with Ctrl+R. {error}") from error
