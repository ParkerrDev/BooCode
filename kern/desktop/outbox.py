"""Serialize desktop send events with private saves. Only the native controller grants release."""
from pathlib import Path

from delivery import Delivery, Outcome, Phase, editors
from delivery_wire import ERRORS, PRESETS, now_ms
from host import Display, read_calls
from preview import LiveReply, Preview
from queue_page import ACTIONS, Queued, QueueAction, StaleQueue, excerpt

BUTTONS = ("submit", "undo", "now", "stop", "withdraw", "resume", "preserve", "reconcile", "pause")
WATCH = (Phase.RELEASED, Phase.ACTIVE)
TERMINAL = (Outcome.COMPLETED, Outcome.FAILED, Outcome.STOPPED, Outcome.INTERRUPTED)


def programs(values):
    enabled = {}
    for value in values:
        provider, sep, path = value.partition("=")
        if (provider not in PRESETS or provider in enabled
                or not sep or not Path(path).is_absolute()):
            raise ValueError("Use one absolute executable path per provider, for example Claude=/path/to/claude.")
        enabled[provider] = Path(path)
    return enabled


def refreshed(scene, state, snapshot, expanded=()):
    """A transcript refresh may never substitute a different layout or change typing."""
    replacement = Display(scene, state)
    try:
        if editors(replacement.window.editors()) != editors(snapshot):
            raise ValueError("The layout changed elsewhere. Reload the workspace with Ctrl+R.")
        for slot, thread, turn in expanded:
            args = replacement.window.saved_calls(slot, turn)
            if args and args[0] == thread:
                try:
                    data = read_calls(scene, args)
                except ERRORS:
                    # A concurrently edited reply can still open collapsed.
                    continue
                if data[48:80] == turn.encode("ascii"):
                    replacement.window.install_calls(data)
    except BaseException:
        replacement.close()
        raise
    return replacement


class Outbox:
    """Worker only. The same serialized worker owns Recovery and Delivery."""

    def __init__(self, scene, recovery, executables, **options):
        self.recovery = recovery
        self.preview = options.get("preview", False)
        self.delivery = Delivery(scene, recovery, executables=executables, **options)
        self.bound = {}

    def close(self):
        self.delivery.close()

    def attach(self, snapshot):
        visible = editors(snapshot)
        live = {e.thread for e in visible}
        for thread, old in list(self.bound.items()):
            if thread not in live:
                if status(old) in (1, 2, 3, 4, 5, 6):
                    raise ValueError("Stop the send before removing its pane.")
                # The native controller keeps any private queue bound to
                # its thread. On return, check for draft conflicts again.
                self.delivery.detach(old.pane)
                del self.bound[thread]
        updates = []
        for editor in visible:
            if editor.thread not in self.bound:
                result = self.delivery.attach(editor)
                self.bound[editor.thread] = result
                updates.append(result)
        return updates

    def save(self, snapshot):
        self.recovery.save(snapshot)
        # Once an unsent prompt is recovered, keep subsequent edits and
        # deletion from resurrecting the old copy on the next restart.
        for editor in editors(snapshot):
            current = self.bound.get(editor.thread)
            if (current and status(current) not in (7, 8) and current.pane.draft.text
                    and current.pane.draft.text != editor.text):
                result = self.act(editor, "sync")
                if result.outcome != Outcome.READY:
                    raise ValueError(result.reason or "Could not update the private send draft.")

    def act(self, editor, command):
        current = self.bound.get(editor.thread)
        if current is None:
            raise ValueError("Reopen the workspace to restore the private send queue.")
        if status(current) == 7 and command != "reconcile":
            if isinstance(command, QueueAction):
                raise StaleQueue()
            return current
        if isinstance(command, QueueAction):
            command.check(editor, current.pane)
            update = self.delivery.act(editor, current.pane, command.action,
                                       index=command.source.index, text=command.text)
        else:
            update = self.delivery.act(editor, current.pane, command)
        self.bound[editor.thread] = update
        return update

    def poll(self, editor, bind):
        update = self.act(editor, "poll")
        grant = None
        if self.preview and bind:
            try:
                grant = Preview.accept(self, editor, update)
            except ERRORS:
                # A missing preview must never interrupt the saved turn.
                pass
        return update, grant


def status(update):
    p = update.pane
    if update.outcome == Outcome.UNCERTAIN or update.reason == "no watcher":
        return 7
    if update.reason == "draft-conflict":
        return 7 if p.phase == Phase.RELEASED else 8
    if p.phase == Phase.HELD:
        return max(1, min(3, (p.left_ms + 999) // 1000))
    if p.phase in WATCH:
        if p.stopping:
            return 6
        return 4 if p.phase == Phase.RELEASED else 5
    return 9 if p.count else 0


def controls(update):
    """A paused follow-up and an active provider can coexist."""
    state = status(update)
    pane = update.pane
    if update.reopen:
        state = 12
    elif state in (4, 5) and pane.count and not pane.running:
        state = 10
    elif state == 9 and not pane.queue[0].route:
        state = 11
    return state, pane.count


def message(update):
    reason = update.reason
    if update.reopen:
        return "Delivery interrupted. Reopen this private session to check the saved turn."
    if status(update) == 7:
        return "Delivery unconfirmed. Check the store before sending again."
    if reason == "draft-conflict":
        return "Keep both puts the recovered text in a paused queue and leaves this draft here."
    if update.outcome == Outcome.BLOCKED:
        return {"local": "Local commands cannot be delivered to a provider.",
                "command": "Local commands cannot join the send queue.",
                "occupied": "Clear the current draft before returning a queued prompt.",
                "review": "Use Edit next to review the recovered prompt.",
                "busy": "Finish or undo the current send first.",
                "invalid": "Enter a valid prompt first.",
                "full": "The queue is full."}.get(reason, reason or "Cannot send this draft.")
    if update.outcome == Outcome.INTERRUPTED:
        return "Delivery interrupted. Check the saved turn before sending again."
    if update.outcome == Outcome.RECOVERED and reason not in ("cancelled", "withdrawn"):
        return "Unsent text recovered. Review it before sending."
    if update.outcome == Outcome.FAILED:
        return "Provider request failed. Check the saved turn."
    if update.outcome == Outcome.STOPPED:
        return "Stopped."
    return ""


class Schedule:
    """UI thread only. Keep at most one deadline per thread. No automatic resubmission."""

    def __init__(self, clock=now_ms):
        self.clock = clock
        self.current = {}
        self.due = {}
        self.last = {}
        self.presented = {}
        self.positions = {}
        self.slots = {}
        self.replies = {}
        self.completed_lists = {}
        self.refresh = False

    def escape(self, thread):
        update = self.current.get(thread)
        if update:
            code = status(update)
            if code in (1, 2, 3):
                return "undo"
            if code in (4, 5):
                return "stop"
            if code == 9:
                return "withdraw"
        return None

    def next(self):
        if self.due:
            thread = min(self.due, key=self.due.get)
            if self.clock() >= self.due[thread]:
                phase = self.current[thread].pane.phase
                return thread, "tick" if phase == Phase.HELD else "poll"
        return None

    def can_copy_draft(self):
        return all(status(item) == 0 for item in self.current.values())

    def in_flight(self, thread):
        update = self.current.get(thread)
        return update is not None and 1 <= status(update) <= 6

    def check_layout(self, snapshot):
        visible = {e.thread for e in editors(snapshot)}
        if any(t not in visible and self.in_flight(t) for t in self.current):
            raise ValueError("Undo or stop the send before replacing this pane.")

    def needs_binding(self, thread):
        reply = self.replies.get(thread)
        return bool(reply and reply.needs_binding)

    def expanded(self, window):
        for reply in self.replies.values():
            reply.capture(window)
        return tuple((self.slots[t], t, turn) for t, turn in self.completed_lists.items()
                     if t in self.slots)

    def show_reply(self, window, update, grant):
        p = update.pane
        reply = self.replies.get(p.thread)
        if reply and (p.phase != Phase.ACTIVE or p.stopping or p.token != reply.token
                      or update.reopen or status(update) in (7, 8) or update.outcome in TERMINAL):
            if reply.capture(window) and not update.reopen and update.turn == reply.turn:
                self.completed_lists[p.thread] = reply.turn
            self.replies.pop(p.thread).retire(window)
            reply = None
        if (update.outcome != Outcome.ACCEPTED or not update.turn or p.stopping
                or p.phase != Phase.ACTIVE or update.reopen):
            return
        if not reply:
            reply = LiveReply(p.thread, p.token, update.turn)
            self.replies[p.thread] = reply
            self.refresh = True
        reply.receive(window, update, grant)

    def accept(self, update, window, grant=None, command=None):
        p = update.pane
        if isinstance(command, QueueAction) and update.reason in ("moved", "editing", "withdrawn"):
            self.positions[p.thread] = command.selection(update)
        self.current[p.thread] = update
        self.due.pop(p.thread, None)
        if update.change and not update.change.apply(window):
            raise ValueError("The draft changed during delivery. Reopen the private session to review both copies.")
        if update.outcome in TERMINAL:
            self.refresh = True
        self.show_reply(window, update, grant)
        if update.reopen or status(update) in (7, 8):
            return
        if p.phase == Phase.HELD:
            delay = max(1, p.left_ms - (status(update) - 1) * 1000)
            self.due[p.thread] = self.clock() + min(1000, delay)
        elif p.phase in WATCH:
            self.due[p.thread] = self.clock() + 125

    def drawn(self):
        # A native frame can advance before GTK has painted the new row.
        self.presented = self.last.copy()

    def visible(self, slot):
        thread = next((t for t, pane in self.slots.items() if pane == slot), None)
        _, source = self.last.get(thread, (None, None))
        if not source or source.slot != slot or self.presented.get(thread) != self.last[thread]:
            raise StaleQueue()
        return source

    def queued(self, window, key, slot, index):
        source = self.visible(slot)
        if source.index != index:
            raise StaleQueue()
        if key in (65, 66):
            self.positions[source.thread] = (index + (1 if key == 65 else -1)) % len(source.entries)
            self.paint(window)
            return None
        return source.request(ACTIONS[key])

    def paint(self, window, reset=False):
        visible = editors(window.editors())
        self.slots = {editor.thread: editor.pane for editor in visible}
        if reset:
            self.completed_lists.clear()
            self.last.clear()
            self.presented.clear()
            self.positions = {t: i for t, i in self.positions.items() if t in self.slots}
            self.current = {e.thread: self.current[e.thread] for e in visible if e.thread in self.current}
            self.replies = {t: reply for t, reply in self.replies.items() if t in self.current}
            for reply in self.replies.values():
                reply.reset()
        for editor in visible:
            update = self.current.get(editor.thread)
            if update is None:
                continue
            labels = controls(update)
            state, count = labels
            source = None
            if count and state not in (7, 8, 12):
                index = min(count - 1, self.positions.get(editor.thread, 0))
                self.positions[editor.thread] = index
                source = Queued.capture(editor.pane, update.pane, index)
            else:
                self.positions.pop(editor.thread, None)
            if self.last.get(editor.thread, ((0, 0), None)) != (labels, source):
                if source:
                    packed = (source.index + 1) * 16 + count
                    window.send(65, editor.pane, state, packed, excerpt(source.entries[source.index].text))
                else:
                    window.send(44, editor.pane, *labels)
            self.last[editor.thread] = labels, source
