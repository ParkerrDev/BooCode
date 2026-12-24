"""Show an explicit choice for one currently bound Grok permission request."""
from time import monotonic_ns

from delivery import Decision, DecisionResult, Phase, Review


def pending(update, now):
    if (update is None or update.reopen or update.pane.phase != Phase.ACTIVE
            or update.pane.stopping or type(update.review) is not Review):
        return None
    item = update.review
    if item.thread == update.pane.thread and item.turn == update.turn and now < item.expires_ns:
        return item
    return None


def decide(outbox, item, choice):
    """Serialized worker. Resolve the latest pane, never substitute a different request."""
    if type(item) is not Review or type(choice) is not Decision:
        return DecisionResult.INVALID
    update = outbox.bound.get(item.thread)
    if pending(update, monotonic_ns()) is not item:
        return DecisionResult.STALE
    return outbox.delivery.decide(update.pane, item, choice)


class Requests:
    """Keep the request the user is reading stable while other panes receive offers."""
    def __init__(self, schedule, submit, clock=monotonic_ns):
        self.schedule, self.submit, self.clock = schedule, submit, clock
        self.item = None
        self.slot = 0
        self.answered = set()

    def current(self, enabled=True):
        now = self.clock()
        offers = {}
        for thread, slot in self.schedule.slots.items():
            item = pending(self.schedule.current.get(thread), now)
            if item and item.thread == thread:
                offers[item] = slot
        self.answered.intersection_update(offers)
        for item in self.answered:
            del offers[item]
        if not enabled:
            self.item = None
        elif self.item not in offers:
            self.item = min(offers, key=lambda i: (i.expires_ns, offers[i]), default=None)
        self.slot = offers.get(self.item, 0)
        return self.item

    def answer(self, displayed, slot, choice):
        if (type(choice) is not Decision or type(displayed) is not Review
                or displayed is not self.item or displayed is not self.current() or slot != self.slot):
            return False
        self.answered.add(displayed)
        self.item = None
        self.submit(displayed, choice)
        return True


class ReviewButton:
    """Only a click or Ctrl+G opens the dialog. No automatic focus changes."""
    def __init__(self, overlay, requests):
        from gi.repository import Gtk
        self.requests = requests
        self.dialog = self.shown = None
        self.button = Gtk.Button(halign=Gtk.Align.CENTER, valign=Gtk.Align.START, margin_top=6)
        self.button.set_focus_on_click(False)
        self.button.set_visible(False)
        self.button.connect("clicked", self.open)
        overlay.add_overlay(self.button)

    def refresh(self, enabled):
        item = self.requests.current(enabled)
        if self.dialog and self.shown != (item, self.requests.slot):
            self.close()
        if item:
            seconds = max(0, (item.expires_ns - self.requests.clock() + 999999999) // 1000000000)
            label = f"Review Grok request · Pane {self.requests.slot} · {seconds}s"
            if self.button.get_label() != label:
                self.button.set_label(label)
            if self.dialog:
                self.timer.set_text(f"Pane {self.requests.slot}   ·   Thread {item.thread}   ·   {seconds}s left")
        self.button.set_visible(item is not None)

    def close(self, *_):
        dialog, self.dialog, self.shown = self.dialog, None, None
        if dialog:
            dialog.destroy()
        return True

    def open(self, *_):
        from gi.repository import Gdk, Gtk, Pango
        if not self.button.get_visible() or self.dialog:
            return
        item = self.requests.current()
        if item is None:
            return
        slot = self.requests.slot
        self.shown = item, slot
        dialog = self.dialog = Gtk.Window(title="Grok permission request", modal=True,
                                          transient_for=self.button.get_root(), destroy_with_parent=True)
        dialog.set_default_size(470, -1)
        dialog.connect("close-request", self.close)
        keys = Gtk.EventControllerKey()
        keys.connect("key-pressed", lambda _, key, *_args: key == Gdk.KEY_Escape and self.close())
        dialog.add_controller(keys)
        body = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14, margin_top=18,
                       margin_bottom=18, margin_start=20, margin_end=20)
        dialog.set_child(body)
        header = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=4)
        title = Gtk.Label(label="Grok permission request", xalign=0)
        title.add_css_class("title-3")
        header.append(title)
        self.timer = Gtk.Label(xalign=0)
        self.timer.add_css_class("dim-label")
        header.append(self.timer)
        body.append(header)
        body.append(Gtk.Separator())
        scroll = Gtk.ScrolledWindow(propagate_natural_height=True, max_content_height=260,
                                    hscrollbar_policy=Gtk.PolicyType.NEVER)
        description = Gtk.Label(xalign=0, yalign=0, wrap=True, wrap_mode=Pango.WrapMode.WORD_CHAR,
                                selectable=True, max_width_chars=48)
        description.set_text(item.description)
        scroll.set_child(description)
        body.append(scroll)
        actions = Gtk.Box(halign=Gtk.Align.END, spacing=10)
        body.append(actions)

        def answer(_, choice):
            if self.dialog is dialog and self.requests.answer(item, slot, choice):
                self.close()
                self.refresh(True)

        deny = Gtk.Button(label="Deny")
        once = Gtk.Button(label="Allow once")
        deny.connect("clicked", answer, Decision.DENY)
        once.connect("clicked", answer, Decision.ALLOW_ONCE)
        actions.append(deny)
        actions.append(once)
        dialog.set_focus(deny)
        self.refresh(True)
        if self.dialog is dialog:
            dialog.present()
