"""Process and pipe adapter for the opt-in terminal. No GTK or desktop session."""
from pathlib import Path
import os
import re
import sys
from tempfile import TemporaryDirectory
from types import SimpleNamespace
from time import monotonic_ns

# This module runs only in the standalone terminal process. Reuse the
# existing durable packet, store proof and watcher codecs with local binaries.
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "desktop"))
import delivery_wire as wire
from delivery_review import Decision, DecisionResult
sys.path.pop(0)
wire.BIN = HERE / ".build"

# Older codecs have no PRESETS and their desktop target omits OpenCode.
# The explicit thread query below carries the profile in its arguments.
PRESETS = getattr(wire, "PRESETS", ("Claude", "Codex", "Grok", "OpenCode"))
TARGET = re.compile(rb'workspace route predecessor\n"(' + wire.HEX + rb')" "(' +
                    wire.HASH + rb')" (?:~|"(' + wire.HASH + rb')")\n')
QUEUE = {"pause", "resume", "select", "earlier", "later", "withdraw", "begin", "amend"}
EVENTS = QUEUE | {"edit", "start", "saved", "tick", "cancel", "release", "stop",
          "interrupted", "shelve"}


class Transport:
    def __init__(self, directory, private, workspace, provider, executable, preview=False, review_grok=False):
        if provider not in PRESETS:
            raise ValueError("Unknown delivery preset")
        if type(review_grok) is not bool or (review_grok and provider != "Grok"):
            raise ValueError("Only Grok supports review")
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
        self.review_grok = review_grok
        self.positions = {}
        self.offers = {}
        self.file_claims = {}
        self.pick_images = {}
        self.staged = {}

    def close(self):
        try:
            for watch in self.watches.values():
                watch.stop()
            for watch in self.watches.values():
                watch.close()
        finally:
            for folder in self.staged.values():
                folder.cleanup()
            self.staged.clear()
            if self.controller:
                self.controller.close()

    def destination(self, claim=b"", image=None, files=0):
        if not self.executable.is_file() or not os.access(self.executable, os.X_OK):
            raise ValueError("Executable unavailable")
        verb = "send-files" if claim else "send-target"
        if len(claim) == 64:
            if image is None:
                image = self.picks.read(self.picks.path(self.slot, self.thread), True)
                self.pick_images[self.thread] = image
            verb, claim = "send-picked", bytes([self.slot]) + claim + image
        scope = (self.project, files) if files else ()
        data = wire.store(self.store, verb, self.thread, self.provider, *scope, data=claim)
        row = TARGET.fullmatch(data)
        if not row or row[1].decode() != self.args[1]:
            raise ValueError("Workspace or target changed")
        return SimpleNamespace(route=row[2].decode(), predecessor=row[3].decode() if row[3] else None)

    def enqueue_files(self, pane, data):
        if len(data) != 65 or not 1 <= data[64] <= 100 or pane.count >= 8:
            return "invalid"
        selection = data[:64]
        if any(row.selection == selection for row in pane.queue):
            return "duplicate"
        source = self.picks.path(self.slot, self.thread)
        try:
            target = self.picks.queued(self.slot, self.thread, selection)
            image = self.picks.read(source, True)
            destination = self.destination(selection, image, data[64])
            # Publish the immutable copy before its durable queue reference.
            if os.path.lexists(target):
                if self.picks.read(target, True) != image:
                    return "target"
            else:
                self.picks.publish(target, b"", image)
        except wire.ERRORS:
            return "target"
        result = self.event(pane, "queue-files", key=pane.token, arg=pane.revision,
                            data=data, destination=destination)
        discard = source if result == "queued" else target
        self.picks.publish(discard, image, b"")
        return result

    def queued_image(self, entry, *, accepted=False):
        path = self.picks.queued(self.slot, self.thread, entry.selection)
        image = self.picks.read(path, True)
        self.picks.verify(self.slot, self.thread, self.project, entry.selection, entry.files,
                          image, accepted=accepted)
        return path, image

    def withdraw_files(self, pane, index, version):
        if index != pane.selected or version != pane.version or pane.draft.text:
            return "stale"
        source = self.picks.path(self.slot, self.thread)
        if os.path.lexists(source):
            return "occupied"
        try:
            path, image = self.queued_image(pane.queue[index])
            self.picks.publish(source, b"", image)
        except wire.ERRORS:
            return "target"
        result = self.event(pane, "withdraw", key=version, arg=index)
        self.picks.publish(path if result == "withdrawn" else source, image, b"")
        return result

    def retire_accepted(self, pane):
        # Inspection holds the private slot. Never touch a live queue
        # reference or an unconfirmed job, even if the turn was saved.
        owned = {row.selection for row in (*pane.queue, pane.job)} if pane else set()
        prefix = f"{self.args[1]}.terminal.{self.slot}.queued.{self.thread}."
        deadline = monotonic_ns() + 250_000_000
        try:
            with os.scandir(self.picks.private) as directory:
                candidates = 0
                for i, entry in enumerate(directory):
                    if i >= 4096 or candidates >= 8 or monotonic_ns() >= deadline:
                        break
                    if not entry.name.startswith(prefix) or not entry.name.endswith(".ktb"):
                        continue
                    token = os.fsencode(entry.name[len(prefix):-4])
                    if token in owned or not re.fullmatch(wire.HASH, token):
                        continue
                    candidates += 1
                    try:
                        self.picks.retire_copy(self.slot, self.thread, self.project, token, deadline)
                    except wire.ERRORS:
                        continue  # Keep every disputed or changed copy.
        except OSError:
            return

    def recover_files(self, pane):
        # A crash during a transfer can leave both private names. The
        # checkpoint decides ownership. Preserve an unrelated newer draft.
        path = self.picks.path(self.slot, self.thread)
        if not os.path.lexists(path):
            return
        try:
            view = self.picks.change(self.slot, self.thread, self.project, 0, bytes(64), b"")
            selection = view[12:76]
            target = self.picks.queued(self.slot, self.thread, selection)
            if not os.path.lexists(target):
                return
            image = self.picks.read(target, True)
            if self.picks.read(path, True) != image:
                return
            # Before an enqueue commits or after a withdrawal commits,
            # only the draft owns the set. In between, only the queue does.
            owned = any(item.selection == selection for item in (*pane.queue, pane.job))
            self.picks.publish(path if owned else target, image, b"")
        except wire.ERRORS:
            return

    def event(self, pane, verb, **kwargs):
        result, self.panes[self.thread] = self.controller.event(pane, verb, **kwargs)
        return result

    def resolve(self, pane, watch):
        probe = self.controller.packet(pane, "probe")
        try:
            proof = wire.store(self.store, "send-resolve", self.thread, data=probe)
        except wire.ERRORS:
            return "uncertain"
        result, self.panes[self.thread] = self.controller.settle(pane, proof, watch)
        if result not in ("active", "interrupted", "reconciled", "recovered"):
            return "uncertain"
        if pane.job.files:
            self.pick_images.pop(self.thread, None)
            if result in ("active", "interrupted", "reconciled"):
                try:
                    path, image = self.queued_image(pane.job, accepted=True)
                    self.picks.publish(path, image, b"")
                except wire.ERRORS:
                    pass  # Preserve a changed or unverified private copy.
        elif result in ("active", "interrupted") and self.thread in self.pick_images:
            # Never delete later typing or a replacement selection on recovery.
            before = self.pick_images.pop(self.thread)
            try:
                self.picks.publish(self.picks.path(self.slot, self.thread), before, b"")
            except (OSError, ValueError):
                pass  # Native source-token matching blocks another release.
        if result == "active" and watch and (watch.preview.reader is not None or watch.reviews):
            self.confirmed[pane.thread] = (watch, pane.token, proof[:96])
        return result

    def live(self, pane, result):
        """Read an ordered event batch only after acceptance of the bound turn."""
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
        if result != "waiting" or watch.preview.reader is None:
            return b""
        watch.preview.read(watch.turn)
        if watch.preview.reader is None:
            if not watch.reviews:
                self.confirmed.pop(self.thread)
            return b"!"
        events = watch.preview.events
        return receipt + events if events else b""

    def current_review(self, pane):
        binding = self.confirmed.get(self.thread)
        if not self.review_grok or not binding or not pane or self.panes.get(self.thread) is not pane:
            return None
        watch, token, receipt = binding
        if (self.watches.get(self.thread) is not watch or watch.thread != self.thread
                or pane.thread != self.thread or pane.token != token or pane.stopping
                or pane.phase != wire.Phase.ACTIVE or not watch.reviews):
            return None
        request = watch.reviews.current
        if (not request or request.thread != self.thread or request.turn != watch.turn
                or request.turn.encode() != receipt[64:]):
            return None
        return request

    def offer(self, pane):
        request = self.current_review(pane)
        if request is None:
            self.offers.pop(self.thread, None)
            return b"", 0
        previous = self.offers.get(self.thread)
        if previous and previous[0] is not request and previous[0].ticket == request.ticket:
            return b"", 0
        left = request.expires_ns - monotonic_ns()
        if left <= 0:
            return b"", 0
        receipt = self.confirmed[self.thread][2]
        packet = receipt + request.ticket.encode("ascii") + request.description.encode()
        self.offers[self.thread] = (request, packet)
        return packet, (left + 999_999_999) // 1_000_000_000

    def answer(self, pane, index, data, decision):
        # Pass the original identity-bearing object to the single-write codec.
        shown = self.offers.get(self.thread)
        if (type(decision) is not Decision or not shown or data != shown[1]
                or self.positions.get(self.thread) != (index, pane.slot)
                or shown[0] is not self.current_review(pane)):
            return "stale"
        del self.offers[self.thread]
        watch = self.watches[self.thread]
        result = watch.reviews.decide(watch.task, shown[0], decision)
        return "answered" if result is DecisionResult.SENT else "refused"

    def request(self, verb, key, version, index, data):
        thread = self.thread
        pipe = self.controller
        if verb == "park":
            # The branch transaction takes all delivery locks itself. Only
            # release an empty controller. The next bind reacquires the slot.
            if self.watches or self.panes or not pipe.request("vacant", 1, 0):
                return "busy"
            pipe.close()
            self.controller = None
            return "parked"
        if verb in ("bind", "inspect"):
            bound = pipe.request(verb, 1, thread)
            if bound is None:
                if verb == "bind":
                    return "full"
                self.retire_accepted(None)
                return "empty"
            self.panes[thread] = bound
            if verb == "inspect":
                self.recover_files(bound)
                self.retire_accepted(bound)
            return "view"
        pane = self.panes[thread]
        if pane.token != key:
            raise ValueError("Stale send event")
        watch = self.watches.get(thread)
        if verb == "queue-picked":
            return self.enqueue_files(pane, data)
        if verb == "withdraw" and index < pane.count and pane.queue[index].files:
            return self.withdraw_files(pane, index, version)
        if verb in ("start-files", "start-picked"):
            expected = 64 if verb == "start-picked" else 96
            if pane.phase != wire.Phase.IDLE or pane.count or len(data) != expected:
                return "target"
            self.file_claims[thread] = data
            verb = "start"
        elif verb in ("start", "close", "cancel"):
            self.file_claims.pop(thread, None)
            self.pick_images.pop(thread, None)
        if verb == "close":
            status = pipe.request("close", pane.slot, thread)
            if status == "closed":
                del self.panes[thread]
            return status
        if verb in ("allow-once", "deny"):
            decision = Decision.ALLOW_ONCE if verb == "allow-once" else Decision.DENY
            return self.answer(pane, index, data, decision)
        if verb == "dispatch":
            packet = pipe.packet(pane, "dispatch")
            try:
                options = {"preview": True, "activity": True} if self.preview else {}
                if self.review_grok:
                    if not 1 <= index <= 4:
                        raise ValueError("Invalid review pane")
                    self.positions[thread] = (index, pane.slot)
                    options["review_ms"] = 60_000
                if self.file_claims.pop(thread, None):
                    self.staged[thread] = TemporaryDirectory(dir="/var/tmp", prefix="p3-files-")
                    options["file_root"] = self.staged[thread].name
                    if thread in self.pick_images:
                        options["picked"] = True
                        path = Path(self.staged[thread].name) / "picked.ktb"
                        with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "wb") as target:
                            target.write(self.pick_images[thread])
                self.watches[thread] = wire.Watch(self.store, thread, self.provider,
                                                  self.executable, 60_000, packet, **options)
                self.watches[thread].preview.ordered = self.preview
            except wire.ERRORS:
                if thread in self.staged:
                    self.staged.pop(thread).cleanup()
                return "lost"
            return "watching"
        if verb == "poll":
            try:
                status = watch.poll()
            except wire.ERRORS:
                status = "lost"
            if isinstance(status, bytes):
                status = self.event(pane, "finish-watch", key=key, data=status)
                if status not in ("idle", "failed", "stopped"):
                    status = "lost"
            if status not in ("waiting", "started"):
                self.watches.pop(thread).close()
                if thread in self.staged:
                    self.staged.pop(thread).cleanup()
            return status
        if verb == "resolve":
            status = self.resolve(pane, watch)
            if watch and status != "active":
                self.watches.pop(thread).close()
                if thread in self.staged:
                    self.staged.pop(thread).cleanup()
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
                if verb == "release" and pane.following:
                    entry = pane.queue[0]
                    self.file_claims.pop(thread, None)
                    self.pick_images.pop(thread, None)
                    if entry.files:
                        path = self.picks.queued(self.slot, thread, entry.selection)
                        image = self.picks.read(path, True)
                        destination = self.destination(entry.selection, image, entry.files)
                        self.file_claims[thread] = entry.selection
                        self.pick_images[thread] = image
                    else:
                        destination = self.destination()
                else:
                    destination = self.destination(self.file_claims.get(thread, b""))
            except wire.ERRORS:
                return "target"
            kwargs.update(destination=destination)
            if verb == "start":
                kwargs["arg"] = pane.revision
        result = self.event(pane, verb, **kwargs)
        if result == "stopping" and watch:
            watch.stop()
        return result

    def review_files(self, entry):
        # The controller already paused and selected this row. Only the
        # store's checked metadata may cross the display pipe.
        try:
            return self.picks.review(self.slot, self.thread, self.project, entry)
        except wire.ERRORS:
            return b""

    def relay(self, task, length):
        header = wire.exact(task, length, 384)
        verb, slot, thread, key, version, index, n, project = header.split()
        self.project = int(project)
        slot, self.thread, key, n = map(int, (slot, thread, key, n))
        if not 1 <= slot <= 16 or self.thread <= 0 or (self.slot and slot != self.slot):
            raise ValueError("Invalid terminal send scope")
        if not self.controller:
            self.slot = slot
            self.controller = wire.Controller(SimpleNamespace(args=self.args, slot=slot), wire.now_ms)
        data = wire.exact(task, n, 131072)
        event = "begin" if verb == b"inspect-row" else verb.decode("ascii")
        result = self.request(event, key, int(version), int(index), data)
        pane = self.panes.get(self.thread)
        state = (pane.phase, pane.token, pane.seconds, pane.count, pane.version,
                 pane.selected, pane.running, pane.following) if pane else (0,) * 8
        preview = pane.queue[pane.selected].text.encode() if pane and pane.count else b""
        text = pane.draft.text.encode() if pane and result in ("view", "recovered", "withdrawn", "reconciled") else b""
        if max(len(text), len(preview)) > 131072:
            raise ValueError("Oversized durable text")
        live = self.live(pane, result)
        offer, seconds = self.offer(pane)
        if self.thread not in self.watches:
            self.positions.pop(self.thread, None)
        files = pane.queue[pane.selected].files if pane and pane.count else 0
        fields = (result, *state, len(text), len(preview), len(live), len(offer), seconds, files)
        response = " ".join(map(str, fields)) + "\n"
        extra = b""
        if verb == b"inspect-row" and result == "editing" and files:
            view = self.review_files(pane.queue[pane.selected])
            extra = len(view).to_bytes(4, "little") + view
        task.stdin.write(response.encode("ascii") + text + preview + live + offer + extra)
        task.stdin.flush()
