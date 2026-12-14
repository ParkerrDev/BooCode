"""Process and pipe adapter for the opt-in terminal. No GTK or desktop session."""
from pathlib import Path
import os
import re
import sys
from types import SimpleNamespace

# This module runs only in the standalone terminal process. Reuse the
# existing durable packet, store proof and watcher codecs with local binaries.
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "desktop"))
import delivery_wire as wire
sys.path.pop(0)
wire.BIN = HERE / ".build"

TARGET = re.compile(rb'workspace route predecessor\n"(' + wire.HEX + rb')" "(' +
                    wire.HASH + rb')" (?:~|"(' + wire.HASH + rb')")\n')
QUEUE = {"pause", "resume", "select", "earlier", "later", "withdraw", "begin", "amend"}
EVENTS = QUEUE | {"edit", "start", "saved", "tick", "cancel", "release", "stop",
          "interrupted", "done", "error", "shelve"}


class Transport:
    def __init__(self, directory, private, workspace, provider, executable, preview=False):
        self.store = Path(directory).absolute()
        self.args = (private, workspace, "terminal")
        self.provider = provider
        self.executable = executable
        self.controller = None
        self.slot = None
        self.panes = {}
        self.watches = {}
        self.preview = preview
        self.confirmed = {}

    def close(self):
        try:
            for watch in self.watches.values():
                watch.stop()
            for watch in self.watches.values():
                watch.close()
        finally:
            if self.controller:
                self.controller.close()

    def destination(self):
        if not self.executable.is_file() or not os.access(self.executable, os.X_OK):
            raise ValueError("Executable unavailable")
        data = wire.store(self.store, "send-target", self.thread, self.provider)
        row = TARGET.fullmatch(data)
        if not row or row[1].decode() != self.args[1]:
            raise ValueError("Workspace or target changed")
        return SimpleNamespace(route=row[2].decode(), predecessor=row[3].decode() if row[3] else None)

    def event(self, pane, verb, **kwargs):
        result, self.panes[self.thread] = self.controller.event(pane, verb, **kwargs)
        return result

    def resolve(self, pane, watch):
        probe = self.controller.packet(pane, "probe")
        try:
            proof = wire.store(self.store, "send-resolve", self.thread, data=probe)
        except wire.ERRORS:
            return "uncertain"
        if len(proof) != 160 or (watch and proof[64:96] != watch.turn.encode()):
            return "uncertain"
        result = self.event(pane, "settle", key=pane.token, data=proof)
        if result == "active" and watch and watch.preview.reader is not None:
            self.confirmed[pane.thread] = (watch, pane.token, proof[:96])
        return result

    def live(self, pane, result):
        """Authenticate before reading. Never wait for a prefix or its continuation."""
        binding = self.confirmed.get(self.thread)
        if not binding:
            return b""
        watch, token, receipt = binding
        if (self.watches.get(self.thread) is not watch or watch.thread != self.thread
                or watch.turn.encode() != receipt[64:] or not pane or pane.token != token
                or pane.phase != wire.Phase.ACTIVE or pane.stopping):
            self.confirmed.pop(self.thread)
            return b"!"
        if result == "active":
            return receipt
        if result != "waiting":
            return b""
        prefix = watch.preview.read(watch.turn)
        if watch.preview.reader is None:
            self.confirmed.pop(self.thread)
            return b"!"
        return receipt + prefix.encode() if prefix else b""

    def request(self, verb, key, version, index, data):
        thread = self.thread
        pipe = self.controller
        if verb == "inspect" and thread not in pipe.threads:
            return "empty"
        if verb in ("bind", "inspect"):
            if thread not in pipe.threads and 0 not in pipe.threads:
                return "full"
            self.panes[thread] = pipe.bind(thread)
            return "view"
        pane = self.panes[thread]
        if pane.token != key:
            raise ValueError("Stale send event")
        watch = self.watches.get(thread)
        if verb == "close":
            status = pipe.request("close", pane.slot, thread)
            if status == "closed":
                pipe.threads[pane.slot-1] = 0
                del self.panes[thread]
            return status
        if verb == "dispatch":
            packet = pipe.packet(pane, "dispatch")
            try:
                options = {"preview": True} if self.preview else {}
                self.watches[thread] = wire.Watch(self.store, thread, self.provider,
                                                  self.executable, 60_000, packet, **options)
            except wire.ERRORS:
                return "lost"
            return "watching"
        if verb == "poll":
            try:
                status = watch.poll()
            except wire.ERRORS:
                status = "lost"
            if status not in ("waiting", "started"):
                self.watches.pop(thread).close()
            return status
        if verb == "resolve":
            status = self.resolve(pane, watch)
            if watch and status != "active":
                self.watches.pop(thread).close()
            return status
        if verb not in EVENTS:
            raise ValueError("Unknown terminal request")
        kwargs = {"key": key}
        if verb in QUEUE:
            kwargs.update(key=version, arg=index, data=data)
        if verb == "shelve":
            kwargs.update(key=pane.revision, arg=version)
        if verb == "edit":
            kwargs.update(key=pane.revision, data=data)
        if verb in ("start", "release"):
            try:
                destination = self.destination()
            except wire.ERRORS:
                return "target"
            kwargs.update(pipe.handles(pane, destination))
            if verb == "start":
                kwargs["arg"] = pane.revision
        result = self.event(pane, verb, **kwargs)
        if result == "stopping" and watch:
            watch.stop()
        return result

    def relay(self, task, length):
        header = wire.exact(task, length, 384)
        verb, slot, thread, key, version, index, n = header.split()
        slot, self.thread, key, n = map(int, (slot, thread, key, n))
        if not 1 <= slot <= 16 or self.thread <= 0 or (self.slot and slot != self.slot):
            raise ValueError("Invalid terminal send scope")
        if not self.controller:
            self.slot = slot
            self.controller = wire.Controller(SimpleNamespace(args=self.args, slot=slot), wire.now_ms)
        data = wire.exact(task, n, 131072)
        result = self.request(verb.decode("ascii"), key, int(version), int(index), data)
        pane = self.panes.get(self.thread)
        state = (pane.phase, pane.token, pane.seconds, pane.count, pane.version,
                 pane.selected, pane.running, pane.following) if pane else (0,) * 8
        preview = pane.queue[pane.selected].text.encode() if pane and pane.count else b""
        text = pane.draft.text.encode() if pane and result in ("view", "recovered", "withdrawn", "reconciled") else b""
        if max(len(text), len(preview)) > 131072:
            raise ValueError("Oversized durable text")
        live = self.live(pane, result)
        response = " ".join(map(str, (result, *state, len(text), len(preview), len(live)))) + "\n"
        task.stdin.write(response.encode("ascii") + text + preview + live)
        task.stdin.flush()
