"""Route GTK signals to the focused workspace composer, including synchronous commits."""
from enum import IntEnum

from ime import Composition, delete_surrounding, surrounding


def platform_runs(text, attrs):
    if attrs is None or not text:
        return ()
    from gi.repository import Pango

    # Font changes within a clause do not create additional clause edges.
    relevant = Pango.AttrList()
    for attr in attrs.get_attributes():
        if attr.klass.type in (Pango.AttrType.UNDERLINE, Pango.AttrType.BACKGROUND):
            relevant.insert(attr.copy())
    spans = []
    size = len(text.encode())
    it = relevant.get_iterator()
    while True:
        a, b = it.range()
        if a >= size:
            break
        underline = it.get(Pango.AttrType.UNDERLINE)
        style = underline.as_int().value if underline else Pango.Underline.NONE
        background = it.get(Pango.AttrType.BACKGROUND) is not None
        spans.append((a, b, int(style) | (int(background) << 3)))
        if not it.next():
            break
    return spans


class Signal(IntEnum):
    FILTER, RESULT, DETACH, START, CHANGE, COMMIT, END, FINISH = range(1, 9)
    RETRIEVE, TICKET, DELETE, DELETED, COMMITTED = range(9, 14)


class Decision(IntEnum):
    IGNORE, HANDLE, RESET, HISTORY, BEGIN, CONVERT, REFUSE, DEFER, READ, USE = range(10)


class InputMethod:
    def __init__(self, widget, factory, defer, redraw, notify, *, router, available=lambda: True):
        self.widget = widget
        self.factory = factory
        self.defer = defer
        self.redraw = redraw
        self.notify = notify
        self.available = available
        self.context = self.window = self.mark = None
        self.cursor = None
        self.route = router.composition

    def signal(self, signal, **fields):
        return self.route(signal, self.mark is not None, **fields)

    def focus(self, window, *, history=False):
        if window is self.window:
            return
        old, self.context = self.context, None
        if old:
            self.signal(Signal.DETACH)
            # Reset and focus_out can both synchronously emit commit.
            if self.mark:
                self.mark.cancel(self.window, history=history)
                self.redraw(False)
            self.mark = self.cursor = None
            old.reset()
            old.focus_out()
            old.set_client_widget(None)
        self.window = window
        if window:
            ctx = self.context = self.factory()
            ctx.connect("preedit-start", self.start)
            ctx.connect("preedit-changed", self.changed)
            ctx.connect("preedit-end", self.end)
            ctx.connect("commit", self.commit)
            ctx.connect("retrieve-surrounding", self.retrieve)
            ctx.connect("delete-surrounding", self.delete)
            ctx.set_client_widget(self.widget)
            ctx.focus_in()

    def retrieve(self, ctx):
        if ctx is not self.context:
            return False
        if self.signal(Signal.RETRIEVE, available=self.available())[0] != Decision.READ:
            return False
        data = surrounding(self.window)
        if data is None:
            return False
        ticket, _, anchor, focus, text = data
        self.signal(Signal.TICKET, value=ticket)
        ctx.set_surrounding_with_selection(text, -1, focus, anchor)
        return True

    def delete(self, ctx, offset, count):
        if ctx is not self.context:
            return False
        op, ticket = self.signal(Signal.DELETE, available=self.available())
        if op == Decision.READ:
            data = surrounding(self.window)
            if data is None:
                return False
            ticket = data[0]
        elif op != Decision.USE:
            return False
        if not delete_surrounding(self.window, ticket, offset, count):
            return False
        self.signal(Signal.DELETED)
        self.redraw(True)
        return True

    def reset(self, *, history=False):
        window = self.window
        self.focus(None, history=history)
        self.focus(window)

    def cancel(self):
        if self.mark:
            self.reset()

    def refuse(self):
        self.reset()
        self.notify("Could not insert composed text. Check the selection and draft length.")

    def begin(self, op):
        if op == Decision.REFUSE:
            self.refuse()
        elif op in (Decision.BEGIN, Decision.CONVERT):
            self.mark = Composition.begin(self.window, reconvert=op == Decision.CONVERT)
            if not self.mark:
                self.refuse()
            elif op == Decision.CONVERT:
                self.redraw(False)

    def start(self, ctx):
        if ctx is self.context:
            self.begin(self.signal(Signal.START, available=self.available())[0])

    def changed(self, ctx):
        if ctx is not self.context or self.signal(Signal.CHANGE)[0] != Decision.HANDLE:
            return
        text, attrs, cursor = ctx.get_preedit_string()
        if self.mark.preedit(self.window, text, cursor, clauses=platform_runs(text, attrs), pango=True):
            self.redraw(False)
        else:
            self.refuse()

    def commit(self, ctx, text):
        if ctx is not self.context:
            return
        op, _ = self.signal(Signal.COMMIT)
        if op == Decision.IGNORE:
            return
        self.begin(op)
        if not self.mark:
            return
        changed = self.mark.commit(self.window, text)
        if changed is None:
            self.refuse()
        else:
            self.signal(Signal.COMMITTED)
            self.mark = None
            self.redraw(changed)

    def end(self, ctx):
        if ctx is self.context:
            op, token = self.signal(Signal.END)
            if op == Decision.DEFER:
                self.defer(self.finish, token)

    def finish(self, token):
        if self.context and self.signal(Signal.FINISH, value=token)[0] == Decision.RESET:
            self.cancel()
        return False

    def apply(self, op):
        if op in (Decision.RESET, Decision.HISTORY):
            self.reset(history=op == Decision.HISTORY)
        return op != Decision.IGNORE

    def filter(self, event, *, treatment=1, cancel_miss=False):
        if self.context is None or event is None:
            return False
        if self.apply(self.signal(Signal.FILTER, value=treatment)[0]):
            return True
        consumed = False
        try:
            consumed = self.context.filter_keypress(event)
        finally:
            op, _ = self.signal(Signal.RESULT, consumed=bool(consumed), cancel_miss=cancel_miss)
            handled = self.apply(op)
        return handled

    def place(self, rect, rectangle):
        if self.context and rect and rect != self.cursor:
            self.cursor = rect
            box = rectangle()
            x, y, w, h = map(round, rect)
            box.x, box.y, box.width, box.height = x, y, max(1, w), max(1, h)
            self.context.set_cursor_location(box)
