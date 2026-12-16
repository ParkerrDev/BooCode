"""Opt-in desktop text delivery. Serialize calls with Recovery on one worker."""
from dataclasses import dataclass, field, replace
from enum import StrEnum
import os
from pathlib import Path
from types import MappingProxyType
from typing import Mapping

from delivery_editor import Change, Editor, editors
from delivery_review import Decision, DecisionResult, Review
from delivery_wire import Controller, ERRORS, PRESETS, Pane, Phase, Target, Watch, now_ms, store, target
from host import Workspace
from recovery import Recovery


class Outcome(StrEnum):
    READY = "ready"
    HELD = "held"
    QUEUED = "queued"
    BLOCKED = "blocked"
    RECOVERED = "recovered"
    STARTING = "starting"
    UNCERTAIN = "uncertain"
    ACCEPTED = "accepted"
    STOPPING = "stopping"
    COMPLETED = "completed"
    STOPPED = "stopped"
    FAILED = "failed"
    INTERRUPTED = "interrupted"


@dataclass(frozen=True)
class Update:
    outcome: Outcome
    pane: Pane
    reason: str = ""
    turn: str | None = None
    change: Change | None = None
    reopen: bool = False
    preview: str | None = field(default=None, repr=False)
    activity: bytes = field(default=b"", repr=False)
    seconds: int | None = None
    review: Review | None = field(default=None, repr=False)
    batch: bytes = field(default=b"", repr=False)


QUEUE = {"begin", "amend", "withdraw", "discard", "earlier", "later", "pause", "resume"}
ACTIONS = QUEUE | {"sync", "preserve", "poll", "reconcile", "submit", "retry", "tick", "now", "undo", "stop"}
RESULTS = {"held": Outcome.HELD, "queued": Outcome.QUEUED, "cancelled": Outcome.RECOVERED,
           "withdrawn": Outcome.RECOVERED, "recovered": Outcome.RECOVERED, "paused": Outcome.READY,
           "editing": Outcome.READY, "moved": Outcome.READY, "discarded": Outcome.READY,
           "stopping": Outcome.STOPPING, "route": Outcome.RECOVERED,
           "intervening": Outcome.RECOVERED, "uncertain": Outcome.UNCERTAIN}


class Delivery:
    """One desktop session. No profile discovery, background retry or GTK dependency."""

    def __init__(self, scene: Workspace, recovery: Recovery, *, executables: Mapping[str, Path],
                 timeout_ms=60_000, clock=now_ms, preview=False, activity=False, review_ms=None, desktop=False):
        if review_ms is not None and (type(review_ms) is not int or not 1 <= review_ms <= 120_000):
            raise ValueError("Grok review requires a wait of 1 to 120000 milliseconds.")
        self._review_ms = review_ms
        if type(preview) is not bool:
            raise ValueError("Preview requires an explicit boolean.")
        if type(activity) is not bool or (activity and not preview):
            raise ValueError("Tool activity requires preview.")
        if desktop and not activity:
            raise ValueError("Desktop replay requires activity.")
        self._desktop = desktop
        self._activity = activity
        self._preview = preview
        if not isinstance(scene, Workspace) or not scene.editable or not isinstance(recovery, Recovery):
            raise ValueError("Delivery needs a writable workspace and private recovery.")
        if not isinstance(executables, Mapping):
            raise ValueError("Delivery requires explicit provider executables.")
        self.executables = MappingProxyType({name: Path(path) for name, path in executables.items()})
        if (not self.executables or self.executables.keys() - set(PRESETS)
                or any(not path.is_absolute() or not path.is_file() or not os.access(path, os.X_OK)
                       for path in self.executables.values())
                or type(timeout_ms) is not int or not 1 <= timeout_ms <= 3_600_000):
            raise ValueError("Choose explicit absolute provider executables and a valid timeout.")
        self.directory = scene.directory.absolute()
        self.recovery = recovery
        self.workspace = recovery.args[1]
        if (not recovery.task or recovery.task.poll() is not None
                or store(self.directory, "workspace-id") != (self.workspace + "\n").encode()):
            raise ValueError("Private recovery does not own this workspace.")
        self.timeout_ms = timeout_ms
        self._watch = {}
        self._current = {}
        self._conflicts = set()
        self._pipe = Controller(recovery, clock, excerpts=True)

    def close(self):
        for watch in self._watch.values():
            watch.stop()
        try:
            for watch in self._watch.values():
                watch.close()
        finally:
            self._watch.clear()
            self._current.clear()
            self._pipe.close()

    def target(self, editor: Editor) -> Target:
        result = target(self.directory, self.workspace, editor)
        path = self.executables.get(result.provider)
        if path is None or not path.is_file() or not os.access(path, os.X_OK):
            raise ValueError("This provider is unavailable or disabled for delivery.")
        return result

    def _publish(self, pane, outcome, reason="", turn=None, change=None):
        self._current[pane.thread] = pane
        review = None
        if pane.phase == Phase.ACTIVE and pane.thread in self._watch:
            watcher = self._watch[pane.thread]
            turn = watcher.turn
            if watcher.reviews and not pane.stopping:
                review = watcher.reviews.current
        return Update(outcome, pane, reason, turn, change, review=review)

    def decide(self, pane: Pane, request: Review, decision: Decision) -> DecisionResult:
        """On the delivery worker, submit one explicit choice for the displayed request."""
        if type(pane) is not Pane or type(request) is not Review or type(decision) is not Decision:
            return DecisionResult.INVALID
        watcher = self._watch.get(pane.thread)
        if (self._current.get(pane.thread) is not pane or pane.phase != Phase.ACTIVE or pane.stopping
                or not watcher or not watcher.reviews or request.thread != pane.thread
                or not watcher.turn or request.turn != watcher.turn):
            return DecisionResult.STALE
        return watcher.reviews.decide(watcher.task, request, decision)

    def attach(self, editor: Editor) -> Update:
        """Bind by thread even after a layout swap. Never release a restored job."""
        if editor.thread in self._watch:
            raise ValueError("Finish or cancel the active watcher before reattaching.")
        reply = self._pipe.request("attach+", 1, editor.thread, data=editor.text.encode())
        if reply is None:
            raise ValueError("Close an empty send pane before opening another.")
        decision, pane = reply
        self._conflicts.discard(pane.thread)
        if decision == "draft-conflict":
            self._conflicts.add(pane.thread)
            return self._publish(pane, Outcome.BLOCKED, decision)
        if decision == "restore":
            return self._save(editor, pane, Outcome.RECOVERED, "restart")
        if decision == "restore-release":
            return self._save(editor, pane, Outcome.UNCERTAIN, "reconcile")
        if decision == "reconcile":
            return self._publish(pane, Outcome.UNCERTAIN, decision)
        if decision != "ready":
            raise ValueError("Invalid private draft decision.")
        return self._publish(pane, Outcome.READY)

    def detach(self, pane: Pane) -> bool:
        """Only an idle native pane with no text may be unbound."""
        if self._current.get(pane.thread) is not pane:
            return False
        answer = self._pipe.request("close", pane.slot, pane.thread)
        if answer != "closed":
            return False
        del self._current[pane.thread]
        return True

    def _save(self, editor, pane, outcome, reason, turn=None):
        change = None
        if editor.text != pane.draft.text:
            change = Change(editor, pane.draft.text)
        try:
            if change:
                editor.checkpoint(self.recovery, change.text)
            if pane.phase == Phase.SAVING:
                reason, pane = self._pipe.event(pane, "saved", key=pane.token)
                if outcome != Outcome.COMPLETED:
                    outcome = RESULTS.get(reason, Outcome.BLOCKED)
        except ERRORS as error:
            # No launch permission until both private checkpoints succeed.
            if pane.phase == Phase.SAVING:
                _, pane = self._pipe.event(pane, "failed", key=pane.token)
            elif reason == "queued" and change:
                _, pane = self._pipe.event(pane, "withdraw", key=pane.version, arg=pane.count-1)
                if pane.count:
                    _, pane = self._pipe.event(pane, "pause", key=pane.version)
            elif change and change.text:
                # The durable draft survived. Let the editor recover it even
                # if the separate session needs a fresh autosave.
                return self._publish(pane, outcome, str(error), turn, change)
            return self._publish(pane, Outcome.BLOCKED, str(error), turn)
        return self._publish(pane, outcome, reason, turn, change)

    def act(self, editor: Editor, pane: Pane, action: str, *, index=0, text="", replay=None) -> Update:
        """Pass the last returned Pane, including on a timer or watcher callback."""
        current = self._current.get(pane.thread)
        if current is not pane or editor.thread != pane.thread:
            return Update(Outcome.BLOCKED, current or pane, "stale")
        if action not in ACTIONS:
            raise ValueError("Unknown delivery action.")
        # Reject values that cannot fit a native request before touching
        # the live controller. Kern checks the queue index and text policy.
        if action in QUEUE and (type(index) is not int or not 0 <= index < 2**63):
            return Update(Outcome.BLOCKED, pane, "index")
        data = b""
        if action == "amend":
            if not isinstance(text, str) or len(text) > 262145:
                return Update(Outcome.BLOCKED, pane, "invalid")
            try:
                data = text.encode()
            except UnicodeEncodeError:
                return Update(Outcome.BLOCKED, pane, "invalid")
            if len(data) > 262145:
                return Update(Outcome.BLOCKED, pane, "invalid")
        try:
            return self._act(editor, pane, action, index, data, replay)
        except ERRORS as error:
            # A broken request/reply pair may have crossed a commit boundary.
            # No later callback can reuse this process or its handles.
            self.close()
            return Update(Outcome.UNCERTAIN, pane, str(error), reopen=True)

    def _act(self, editor, pane, action, index, data, replay):
        warning = ""
        if pane.thread in self._conflicts:
            if action == "reconcile" and pane.phase == Phase.RELEASED:
                return self._resolve(editor, pane, None)
            if action != "preserve":
                return Update(Outcome.BLOCKED, pane, "draft-conflict")
            result, pane = self._pipe.event(pane, "shelve", key=pane.revision, arg=pane.version)
            if result != "paused":
                return self._publish(pane, Outcome.BLOCKED, result)
            self._conflicts.remove(pane.thread)
        if editor.text != pane.draft.text:
            if action in ("sync", "preserve", "undo", "stop"):
                try:
                    editor.checkpoint(self.recovery)
                except ERRORS as error:
                    if action not in ("undo", "stop"):
                        return self._publish(pane, Outcome.BLOCKED, str(error))
                    warning = str(error)
            result, pane = self._pipe.event(pane, "edit", key=pane.revision, data=editor.text.encode())
            if result != "edited":
                return self._publish(pane, Outcome.BLOCKED, result)
        if action in ("sync", "preserve"):
            return self._publish(pane, Outcome.READY)
        if action == "poll":
            return self._poll(editor, pane, replay)
        if action == "reconcile":
            if pane.thread in self._watch or pane.phase != Phase.RELEASED:
                return self._publish(pane, Outcome.BLOCKED, "no abandoned release")
            return self._resolve(editor, pane, None)
        if action in ("submit", "retry"):
            try:
                destination = self.target(editor)
            except ERRORS as error:
                return self._publish(pane, Outcome.BLOCKED, str(error))
            verb = "start" if action == "submit" else "retry"
            key = pane.token if action == "submit" else pane.retry
            result, pane = self._pipe.event(pane, verb, key=key, arg=pane.revision, destination=destination)
        elif action in QUEUE:
            result, pane = self._pipe.event(pane, action, key=pane.version, arg=index, data=data)
        else:
            verb = "cancel" if action == "undo" else action
            result, pane = self._pipe.event(pane, verb, key=pane.token)
            if result == "ready":
                return self._release(editor, pane)
            if result == "stopping" and pane.thread in self._watch:
                self._watch[pane.thread].stop()
        update = self._save(editor, pane, RESULTS.get(result, Outcome.BLOCKED), result)
        return replace(update, reason=warning) if warning else update

    def _release(self, editor, pane):
        try:
            destination = self.target(editor)
            editor.checkpoint(self.recovery)
        except ERRORS as error:
            _, pane = self._pipe.event(pane, "failed", key=pane.token)
            return self._save(editor, pane, Outcome.RECOVERED, str(error))
        result, pane = self._pipe.event(pane, "release", key=pane.token, destination=destination)
        if result != "released":
            if pane.phase == Phase.READY:
                _, pane = self._pipe.event(pane, "cancel", key=pane.token)
            return self._save(editor, pane, Outcome.RECOVERED, result)
        packet = self._pipe.packet(pane, "dispatch")
        try:
            self._watch[pane.thread] = Watch(self.directory, pane.thread, destination.provider,
                                             self.executables[destination.provider], self.timeout_ms,
                                             packet, preview=self._preview, activity=self._activity,
                                             review_ms=self._review_ms, desktop=self._desktop)
        except ERRORS as error:
            return self._resolve(editor, pane, None, str(error))
        return self._publish(pane, Outcome.STARTING)

    def _resolve(self, editor, pane, watcher, reason=""):
        query = self._pipe.packet(pane, "probe")
        try:
            proof = store(self.directory, "send-resolve", pane.thread, data=query)
        except ERRORS as error:
            if watcher:
                self._watch.pop(pane.thread).close()
            return self._publish(pane, Outcome.UNCERTAIN, str(error))
        result, pane = self._pipe.settle(pane, proof, watcher)
        if result == "recovered" and pane.thread in self._conflicts:
            return self._publish(pane, Outcome.RECOVERED, "draft-conflict")
        if result == "recovered":
            return self._save(editor, pane, Outcome.RECOVERED, reason or "absent")
        if result not in ("active", "reconciled"):
            if watcher:
                self._watch.pop(pane.thread).close()
            reason = {"incomplete": "Incomplete send decision.",
                      "disagree": "Watcher and store disagree on the accepted turn."}.get(result, result)
            return self._publish(pane, Outcome.UNCERTAIN, reason)
        turn = proof[64:96].decode("ascii")
        if watcher:
            return self._publish(pane, Outcome.ACCEPTED, result, turn)
        if result == "active":
            _, pane = self._pipe.event(pane, "interrupted", key=pane.token)
        return self._publish(pane, Outcome.INTERRUPTED, reason or result, turn)

    def _poll(self, editor, pane, replay):
        watcher = self._watch.get(pane.thread)
        if not watcher:
            return self._publish(pane, Outcome.BLOCKED, "no watcher")
        try:
            status = watcher.poll()
        except ERRORS as error:
            self._watch.pop(pane.thread).close()
            if pane.phase == Phase.RELEASED:
                return self._resolve(editor, pane, None, str(error))
            _, pane = self._pipe.event(pane, "interrupted", key=pane.token)
            return self._publish(pane, Outcome.INTERRUPTED, str(error), watcher.turn)
        if status == "waiting":
            outcome = Outcome.ACCEPTED if watcher.turn else Outcome.STARTING
            update = self._publish(pane, outcome, turn=watcher.turn)
            if self._preview and watcher.turn and pane.phase == Phase.ACTIVE and not pane.stopping:
                text = watcher.preview.read(watcher.turn, replay)
                seconds = watcher.elapsed_seconds() if self._activity else None
                return replace(update, preview=text, activity=watcher.preview.activity,
                               batch=watcher.preview.events, seconds=seconds)
            return update
        if status == "started":
            return self._resolve(editor, pane, watcher)
        self._watch.pop(pane.thread).close()
        status, pane = self._pipe.event(pane, "finish-watch", key=pane.token, data=status)
        outcome = {"idle": Outcome.COMPLETED, "failed": Outcome.FAILED, "stopped": Outcome.STOPPED}
        if status not in outcome:
            _, pane = self._pipe.event(pane, "interrupted", key=pane.token)
            return self._publish(pane, Outcome.INTERRUPTED, "Watcher completion does not match the launch.",
                                 watcher.turn)
        return self._save(editor, pane, outcome[status], status, watcher.turn)
