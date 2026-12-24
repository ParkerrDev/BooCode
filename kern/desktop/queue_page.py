"""One private editor per displayed follow-up. The controller owns all queue mutations."""
from dataclasses import dataclass, field, replace

from delivery_wire import Entry
from host import Display, HERE

ACTIONS = {67: "earlier", 68: "later", 69: "begin", 70: "withdraw"}


class StaleQueue(ValueError):
    def __init__(self):
        super().__init__("The queue changed. Check the current prompt before trying again.")


@dataclass(frozen=True)
class Queued:
    slot: int
    thread: int
    version: int
    entries: tuple[Entry, ...] = field(repr=False)
    index: int

    @classmethod
    def capture(cls, slot, pane, index):
        if not 1 <= slot <= 4 or not 0 <= index < len(pane.queue) <= 9:
            raise StaleQueue()
        return cls(slot, pane.thread, pane.version, pane.queue, index)

    def front(self):
        return replace(self, index=0)

    def request(self, action, text=""):
        return QueueAction(self, action, text)


@dataclass(frozen=True)
class QueueAction:
    source: Queued
    action: str
    text: str = field(default="", repr=False)

    def check(self, editor, pane):
        if (self.action not in ("earlier", "later", "begin", "amend", "withdraw", "pause", "resume")
                or editor.thread != self.source.thread
                or self.source != Queued.capture(editor.pane, pane, self.source.index)):
            raise StaleQueue()

    def editing(self, update):
        source = self.source
        target = Queued.capture(source.slot, update.pane, update.pane.selected)
        if (self.action != "begin" or update.reason != "editing" or update.pane.running
                or target.thread != source.thread or target.entries[target.index] != source.entries[source.index]):
            raise StaleQueue()
        return target


class QueuePage(Display):
    def __init__(self, scene, source):
        self.source = source
        table = f"table queued_edit {{\n  slot position\n  {source.slot} {source.index + 1}\n}}\n"
        super().__init__(scene, page=(HERE / "catalog.kn").read_bytes() + table.encode())
        try:
            text = source.entries[source.index].text
            size = len(text.encode())
            self.window.send(31, 1, size, size, text)
            if self.changed():
                raise ValueError("Cannot open the complete queued prompt.")
        except BaseException:
            self.close()
            raise

    def saved(self, request, result):
        # If typing arrived during the save, keep this editor open against
        # the newly acknowledged version. Never rebase a rejected edit.
        old = self.source
        current = Queued.capture(old.slot, result.pane, old.index)
        if (old != request.source or request.action != "amend" or result.reason != "paused"
                or current.thread != old.thread or result.pane.running or current.version == old.version
                or current.entries[old.index] != replace(old.entries[old.index], text=request.text)):
            raise StaleQueue()
        self.source = current

    def changed(self):
        return self.window.record()[1] != self.source.entries[self.source.index].text.encode()

    def amendment(self):
        return self.source.request("amend", self.window.record()[1].decode())
