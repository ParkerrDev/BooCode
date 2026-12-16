"""Serialize desktop send events with private saves. Only the native controller grants release."""
from dataclasses import dataclass
from struct import pack, unpack
import subprocess

from delivery import Delivery, Outcome, Update, editors
from delivery_wire import BIN, ERRORS, exact, now_ms
from host import Display, deadline, read_calls
from recovery import finish
from preview import LiveReply, Preview
from queue_page import ACTIONS, Queued, QueueAction, StaleQueue

BUTTONS = ("submit", "undo", "now", "stop", "withdraw", "resume", "preserve", "reconcile", "pause")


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


@dataclass(frozen=True, kw_only=True)
class Presented(Update):
    state: int
    copy_draft: bool
    hold_pane: bool
    sync_draft: bool
    reconcile_only: bool
    label: int
    escape: str | None
    terminal: bool
    retire: bool
    live: bool
    delay: int
    timer: str
    selection: int
    note: str


def present(task, update, queue_action=False):
    pane = update.pane
    outcome = update.outcome.encode()
    reason = update.reason.encode() if len(update.reason) <= 16 else b"?"
    if len(reason) > 16:
        reason = b"?"
    route = bool(pane.queue and pane.queue[0].route)
    data = pack("<8Bq16s16s", pane.phase, pane.count, pane.stopping, pane.running, route,
                update.reopen, len(outcome), len(reason), pane.left_ms, outcome, reason)
    with deadline(task):
        task.stdin.write(data)
        task.stdin.flush()
        code, label, key, done, retire, live, size, fallback, delay, poll = unpack("<8BIB", exact(task, 13, 13))
        if code > 9 or label > 12 or key > 3 or poll >> 6 != 2 or max(done, retire, live, fallback) > 1 or delay > 1000:
            raise ValueError("Invalid outbox presentation.")
        text = exact(task, size, 147).decode()
    return Presented(**vars(update), state=code, label=label, escape=(None, "undo", "stop", "withdraw")[key],
                     copy_draft=bool(poll & 4), hold_pane=bool(poll & 8),
                     sync_draft=bool(poll & 16), reconcile_only=bool(poll & 32),
                     terminal=bool(done), retire=bool(retire), live=bool(live), delay=delay,
                     selection=pane.selected+1 if queue_action and poll & 2 else 0,
                     timer=("tick", "poll")[poll & 1], note=update.reason if fallback else text)


def binding_header(bound):
    return pack("<I", 255) + bytes(item.state for item in bound.values()).ljust(4, b"\0") + thread_ids(bound)


def thread_ids(ids):
    threads = tuple(ids)
    if len(threads) > 4:
        raise ValueError("Too many delivery panes.")
    return pack("<4q", *threads, *([0]*(4-len(threads))))


class Outbox:
    """Worker only. The same serialized worker owns Recovery and Delivery."""

    def __init__(self, scene, recovery, executables, **options):
        self.recovery = recovery
        self.preview = options.get("preview", False)
        self.delivery = Delivery(scene, recovery, executables=executables,
                                 desktop=options.get("activity", False), **options)
        self.bound = {}
        try:
            self.task = subprocess.Popen([BIN / "outbox"], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        except OSError:
            self.delivery.close()
            raise

    def close(self):
        try:
            self.delivery.close()
        finally:
            finish(self.task)

    def attach(self, snapshot):
        visible = editors(snapshot)
        request = binding_header(self.bound) + thread_ids(e.thread for e in visible)
        with deadline(self.task):
            self.task.stdin.write(request)
            self.task.stdin.flush()
            result = exact(self.task, 1, 1)[0]
            if result == 2:
                raise ValueError("Stop the send before removing its pane.")
            if result != 1:
                raise ValueError("Invalid delivery layout.")
            plan = exact(self.task, 8, 8)
            if max(plan) > 1:
                raise ValueError("Invalid delivery bindings.")
        for remove, thread in zip(plan, tuple(self.bound)):
            if remove:
                self.delivery.detach(self.bound[thread].pane)
                del self.bound[thread]
        updates = []
        for add, editor in zip(plan[4:], visible):
            if add:
                result = present(self.task, self.delivery.attach(editor))
                self.bound[editor.thread] = result
                updates.append(result)
        return updates

    def save(self, snapshot):
        self.recovery.save(snapshot)
        # Once an unsent prompt is recovered, keep subsequent edits and
        # deletion from resurrecting the old copy on the next restart.
        for editor in editors(snapshot):
            current = self.bound.get(editor.thread)
            if (current and current.sync_draft and current.pane.draft.text
                    and current.pane.draft.text != editor.text):
                result = self.act(editor, "sync")
                if result.outcome != Outcome.READY:
                    raise ValueError(result.reason or "Could not update the private send draft.")

    def act(self, editor, command, *, replay=False):
        current = self.bound.get(editor.thread)
        if current is None:
            raise ValueError("Reopen the workspace to restore the private send queue.")
        if current.reconcile_only and command != "reconcile":
            if isinstance(command, QueueAction):
                raise StaleQueue()
            return current
        if isinstance(command, QueueAction):
            command.check(editor, current.pane)
            update = self.delivery.act(editor, current.pane, command.action,
                                       index=command.source.index, text=command.text)
        else:
            update = self.delivery.act(editor, current.pane, command, replay=replay)
        update = present(self.task, update, isinstance(command, QueueAction))
        self.bound[editor.thread] = update
        return update

    def poll(self, editor, bind):
        update = self.act(editor, "poll", replay=bind)
        grant = None
        if self.preview and bind:
            try:
                grant = Preview.accept(self, editor, update)
            except ERRORS:
                # A missing preview must never interrupt the saved turn.
                pass
        return update, grant


def status(update):
    return update.state


def controls(update):
    return update.label, update.pane.count


def message(update):
    return update.note


class Schedule:
    """UI thread only. Keep at most one deadline per thread. No automatic resubmission."""

    def __init__(self, clock=now_ms):
        self.clock = clock
        self.current = {}
        self.timers = bytes(64)
        self.due = None
        self.receipt = bytes(36)
        self.renderer = None
        self.paint_pending = False
        self.slots = {}
        self.replies = {}
        self.completed_lists = {}
        self.refresh = False

    def escape(self, thread):
        update = self.current.get(thread)
        return update.escape if update else None

    @staticmethod
    def timer_request(window, delay, data):
        window.request(111, delay, 0, 0, data)
        slot = exact(window.task, 1, 1)[0]
        if slot > 4:
            raise ValueError("Delivery timers no longer match the workspace.")
        return slot, exact(window.task, 64, 64), unpack("<4q", exact(window.task, 32, 32))

    def schedule_timer(self, window, thread=0, delay=0):
        data = pack("<qq", thread, self.clock()) + self.timers
        slot, self.timers, panes = self.timer_request(window, delay, data)
        first, deadline_ms = unpack("<qq", self.timers[:16])
        self.due = (deadline_ms, first, slot) if slot else None
        return panes

    def cancel_tick(self, window):
        if window is self.renderer and self.due:
            self.schedule_timer(window, self.due[1])

    def next(self, window):
        if self.due and window is self.renderer:
            deadline_ms, thread, slot = self.due
            if self.clock() >= deadline_ms:
                return self.current[thread].timer, slot
        return None

    def can_copy_draft(self):
        return all(item.copy_draft for item in self.current.values())

    def in_flight(self, thread):
        update = self.current.get(thread)
        return update is not None and update.hold_pane

    def check_layout(self, window):
        window.request(111, 0, 0, 0, binding_header(self.current))
        result = exact(window.task, 1, 1)[0]
        if result == 2:
            raise ValueError("Undo or stop the send before replacing this pane.")
        if result != 1:
            raise ValueError("Invalid delivery layout.")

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
        if reply and (update.retire or p.token != reply.token):
            if reply.capture(window) and not update.reopen and update.turn == reply.turn:
                self.completed_lists[p.thread] = reply.turn
            self.replies.pop(p.thread).retire(window)
            reply = None
        if not update.live or not update.turn:
            return
        if not reply:
            reply = LiveReply(p.thread, p.token, update.turn)
            self.replies[p.thread] = reply
            self.refresh = True
        reply.receive(window, update, grant)

    def accept(self, update, window, grant=None):
        p = update.pane
        previous = self.current.get(p.thread)
        self.current[p.thread] = update
        if update.change and not update.change.apply(window):
            raise ValueError("The draft changed during delivery. Reopen the private session to review both copies.")
        if update.terminal:
            self.refresh = True
        self.show_reply(window, update, grant)
        if window is self.renderer and (not previous or controls(previous) != controls(update)
                or previous.pane.version != p.version or previous.pane.queue != p.queue):
            self.project(window, self.slots[p.thread], update, 0, update.selection)
        if update.delay or self.due:
            self.schedule_timer(window, p.thread, update.delay)

    def drawn(self, window):
        if self.paint_pending and window is self.renderer:
            window.request(110, 0, 0, 0, "")
            self.paint_pending = False

    def visible(self, slot, index=None):
        if not self.renderer or slot not in self.slots.values() or (index is not None and not 0 <= index < 9):
            raise StaleQueue()
        self.renderer.request(110, slot, 0 if index is None else index+1, 0, "")
        thread, version, position = unpack("<qqB", exact(self.renderer.task, 17, 17))
        update = self.current.get(thread)
        if not update or self.slots.get(thread) != slot or update.pane.version != version:
            raise StaleQueue()
        return Queued.capture(slot, update.pane, position-1)

    def queued(self, window, key, slot, index):
        if window is not self.renderer:
            raise StaleQueue()
        source = self.visible(slot, index)
        if key in (65, 66):
            self.project(window, slot, self.current[source.thread], key, index+1)
            return None
        return source.request(ACTIONS[key])

    def bind_renderer(self, window):
        panes = self.schedule_timer(window)
        self.slots = {t: i for i, t in enumerate(panes, 1) if t}
        self.completed_lists.clear()
        self.renderer = window
        self.paint_pending = False
        self.current = {t: self.current[t] for t in self.slots if t in self.current}
        self.replies = {t: reply for t, reply in self.replies.items() if t in self.current}
        for reply in self.replies.values():
            reply.reset()
        restore, self.receipt = self.receipt, bytes(36)
        for thread, update in self.current.items():
            self.project(window, self.slots[thread], update, 1, 0, restore)

    def project(self, window, slot, update, action, hint, restore=b""):
        pane = update.pane
        labels = controls(update)
        window.request(109, slot, *labels, pack("<II", hint, action) + pane.panel + restore)
        position, = unpack("<B", exact(window.task, 1, 1))
        if position == 254 and action in (65, 66):
            return
        if position > pane.count:
            raise StaleQueue()
        self.receipt = exact(window.task, 36, 36)
        window.receive()
        self.paint_pending |= bool(position)
