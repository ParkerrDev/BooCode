"""Carry store metadata and optional usage readings in separate native tables."""
from dataclasses import dataclass, field
from pathlib import Path
import subprocess
import time

from host import Display, HERE, Workspace

EMPTY = b"""table limit_accounts {
kind name enabled signed_in plan status credits expires
}
table limit_windows {
owner label used minutes reset credit
}
"""


@dataclass(frozen=True)
class Reports:
    groups: tuple = field(repr=False)

    def __post_init__(self):
        if not 1 <= len(self.groups) <= 32 or any(len(group) != 5 for group in self.groups):
            raise ValueError("Supply one to 32 usage reports with five arguments each.")

    def read(self, stamp):
        # The converter checks identity, duplicate selections and freshness
        # for the whole batch. Keep the resulting snapshot on the pipe.
        args = [item for group in self.groups for item in group]
        result = subprocess.run([HERE / "build/limits-report", str(stamp), *args],
                                input=b"", capture_output=True, timeout=15)
        if result.returncode or result.stderr or not 0 < len(result.stdout) <= 262144:
            reason = result.stderr[:256].decode(errors="replace").strip()
            raise ValueError(reason or "Could not load the supplied usage reports.")
        return result.stdout


def limits_page(scene, path=None, *, now=None):
    if not isinstance(scene, Workspace) or not scene.editable:
        raise ValueError("Usage limits require a writable workspace.")
    stamp = int(time.time()) if now is None else now
    if type(stamp) is not int or not 0 <= stamp <= 4294967295:
        raise ValueError("Invalid limits clock.")
    data = EMPTY
    if isinstance(path, Reports):
        data = path.read(stamp)
    elif path is not None:
        source = Path(path)
        if not source.is_file():
            raise ValueError("Limits snapshot must be a regular file.")
        with source.open("rb") as stream:
            data = stream.read(262145)
        if not data or len(data) > 262144:
            raise ValueError("Empty or oversized limits snapshot.")
    return LimitsPage(scene, data, path is not None, stamp)


def _accounts(scene, *args, data=b""):
    cmd = [HERE / "build/accounts", scene.directory, *args]
    result = subprocess.run(cmd, input=data, capture_output=True, timeout=15)
    if result.returncode:
        error = result.stderr.decode(errors="replace").strip()
        if "Provider changed" in error or "Unknown provider" in error:
            raise ValueError("Profile changed elsewhere. Reload with Ctrl+R before trying again.")
        if "unique provider name" in error:
            raise ValueError("Use a unique name up to 48 UTF-8 bytes. Check spelling and punctuation.")
        raise ValueError(error or "Could not access local profiles.")
    return result.stdout


# Match the built-in adapter. No home, usage file or collector is set.
CODEX = b" 5:codex [4:exec 21:--skip-git-repo-check 9:--sandbox 15:workspace-write 1:-] - - -\n"


class LimitsPage(Display):
    def __init__(self, scene, data, supplied, stamp, target=0):
        self.scene, self.snapshot, self.supplied = scene, data, supplied
        rows = _accounts(scene, "list")
        if len(rows) > 524288:
            raise ValueError("Profile table exceeds the 512 KiB limits page budget.")
        if not rows.startswith(b"id version name command enabled supported lean\n"):
            raise ValueError("Invalid local profile table.")
        profiles = b"table limit_profiles {\n" + rows + b"}\n"
        clock = (f"table limit_clock {{\nnow supplied accounts\n"
                 f"{stamp} {int(supplied)} {target}\n}}\n").encode()
        super().__init__(scene, page=(HERE / "catalog.kn").read_bytes() + profiles + clock + data)
        if self.window.tree[0].key != "limits":
            self.close()
            raise ValueError("Invalid limits snapshot.")

    def change(self, action, args, body=b""):
        if action == "limit-add" and not args:
            if not 1 <= len(body) <= 48:
                raise ValueError("Enter a profile name up to 48 UTF-8 bytes.")
            record = b"=" + str(len(body)).encode() + b":" + body + CODEX
            _accounts(self.scene, "add", data=record)
            target = 65
        elif action in ("limit-show", "limit-hide") and 3 <= len(args) <= 50:
            target, version, *octets = args
            if not 1 <= target <= 64 or not 0 <= version < 2**63 or body:
                raise ValueError("Invalid profile selection.")
            name = bytes(octets).decode()
            _accounts(self.scene, action.removeprefix("limit-"), name, str(version))
        else:
            raise ValueError("Invalid profile change.")
        # Reuse the validated snapshot. Only an explicit reload replaces it.
        try:
            return LimitsPage(self.scene, self.snapshot, self.supplied, int(time.time()), target)
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            raise ValueError("Profile saved. Reopen Usage limits to refresh the list.") from error


def unavailable(window, _account, request):
    # A file can describe readings. It never grants the ability to spend.
    return window.action(77, request, 9)


def tick(window):
    return window.action(78, int(time.time()))
