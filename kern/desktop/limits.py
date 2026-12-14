"""Carry store metadata and optional usage readings in separate native tables."""
from dataclasses import dataclass, field
from pathlib import Path
import subprocess
import time

from codex_limits import Batch, Live, identity, tables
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


def limits_page(scene, path=None, *, now=None, target=0):
    if not isinstance(scene, Workspace) or not scene.editable:
        raise ValueError("Usage limits require a writable workspace.")
    stamp = int(time.time()) if now is None else now
    if type(stamp) is not int or not 0 <= stamp <= 4294967295:
        raise ValueError("Invalid limits clock.")
    data = EMPTY
    if isinstance(path, Live):
        batch = Batch(path, lambda: _accounts(scene, "codex-links"))
        page = LimitsPage(scene, EMPTY, True, stamp, target, batch=batch)
        batch.start()
        return page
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
    def __init__(self, scene, data, supplied, stamp, target=0, *, batch=None):
        self.batch = batch
        sources = b""
        if batch:
            sources, data = tables(batch.rows, batch.results)
            if not any(row.home for row in batch.rows):
                supplied = False
        self.scene, self.snapshot, self.supplied = scene, data, supplied
        rows = _accounts(scene, "list")
        if batch:
            batch.validate()
        if len(rows) > 524288:
            raise ValueError("Profile table exceeds the 512 KiB limits page budget.")
        if not rows.startswith(b"id version name command enabled supported lean\n"):
            raise ValueError("Invalid local profile table.")
        profiles = b"table limit_profiles {\n" + rows + b"}\n"
        clock = (f"table limit_clock {{\nnow supplied accounts\n"
                 f"{stamp} {int(supplied)} {target}\n}}\n").encode()
        super().__init__(scene, page=(HERE / "catalog.kn").read_bytes() + sources + profiles + clock + data)
        if self.window.tree[0].key != "limits":
            self.close()
            raise ValueError("Invalid limits snapshot.")

    def close(self):
        if self.batch:
            self.batch.stop.set()
        super().close()

    def refreshed(self, position):
        page = None
        try:
            if self.batch.future is None:
                self.batch.validate()
                page = limits_page(self.scene, self.batch.live)
            else:
                self.batch.finish()
                page = LimitsPage(self.scene, EMPTY, True, int(time.time()), batch=self.batch)
            if page.window.action(80, *position)[0] != "redraw":
                raise ValueError("Could not restore the account selection.")
            # Transfer sole responsibility for stopping in-flight readers.
            if page.batch is self.batch:
                self.batch = None
            return page
        except Exception:
            self.batch.stop.set()
            if page:
                page.close()
            raise

    def bind(self, action, args, folder=None):
        if not self.batch or len(args) < 3 or not 1 <= args[0] <= len(self.batch.rows):
            raise ValueError("Invalid Codex profile.")
        target, version, *octets = args
        row = self.batch.rows[target-1]
        if version != row.version or bytes(octets).decode() != row.name:
            raise ValueError("Choose the profile again.")
        live = self.batch.live
        self.batch.validate()
        if action == "limit-link" and folder is not None:
            path = str(folder)
            key = identity(path, live.root)
            raw = path.encode()
            _accounts(self.scene, "link-codex", row.name, str(version),
                      data=len(raw).to_bytes(4, "little") + raw)
            live.homes[row.name] = (path, key)
        elif action == "limit-unlink" and folder is None:
            _accounts(self.scene, "unlink-codex", row.name, str(version))
            live.homes.pop(row.name, None)
        else:
            raise ValueError("Invalid account action.")
        return self._reload(target)

    def _reload(self, target):
        try:
            if self.batch:
                self.batch.stop.set()
                return limits_page(self.scene, self.batch.live, target=target)
            return LimitsPage(self.scene, self.snapshot, self.supplied, int(time.time()), target)
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            raise ValueError("Profile saved. Reopen Usage limits to refresh the list.") from error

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
        return self._reload(target)


def unavailable(window, _account, request):
    # A file can describe readings. It never grants the ability to spend.
    return window.action(77, request, 9)


def tick(window):
    return window.action(78, int(time.time()))
