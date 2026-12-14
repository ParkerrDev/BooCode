"""Route GTK signals to the focused workspace composer, including synchronous commits."""
from ime import Composition, ranges


class InputMethod:
    def __init__(self, widget, factory, defer, redraw, notify):
        self.widget = widget
        self.factory = factory
        self.defer = defer
        self.redraw = redraw
        self.notify = notify
        self.context = self.window = self.mark = None
        self.filtering = self.handled = False
        self.ending = self.cursor = None

    def focus(self, window):
        if window is self.window:
            return
        old, self.context = self.context, None
        if old:
            # Reset and focus_out can both synchronously emit commit.
            if self.mark:
                self.mark.cancel(self.window)
                self.redraw(False)
            self.mark = self.ending = self.cursor = None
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
            ctx.set_client_widget(self.widget)
            ctx.focus_in()

    def reset(self):
        window = self.window
        self.focus(None)
        self.focus(window)

    def cancel(self):
        if self.mark:
            self.reset()

    def refuse(self):
        self.handled = True
        self.reset()
        self.notify("Could not insert composed text. Check the selection and draft length.")

    def start(self, ctx):
        if ctx is not self.context:
            return
        self.handled = True
        self.ending = None
        if not self.mark:
            self.mark = Composition.begin(self.window)
            if not self.mark:
                self.refuse()

    def changed(self, ctx):
        if ctx is not self.context or not self.mark:
            return
        self.handled = True
        text, _, cursor = ctx.get_preedit_string()
        if self.mark.preedit(self.window, text, cursor):
            self.redraw(False)
        else:
            self.refuse()

    def commit(self, ctx, text):
        if ctx is not self.context:
            return
        if not self.mark:
            # A plain key can commit without a preedit. A delayed callback
            # without its original selection must never open a new one.
            if not self.filtering:
                return
            self.start(ctx)
            if not self.mark:
                return
        self.handled = True
        changed = self.mark.commit(self.window, text)
        if changed is None:
            self.refuse()
        else:
            self.ending = self.mark = None
            self.redraw(changed)

    def end(self, ctx):
        if ctx is self.context and self.mark:
            self.handled = True
            self.ending = self.mark
            if not self.filtering:
                self.defer(self.finish, self.mark)

    def finish(self, mark):
        # GTK emits preedit-end before the commit in the same event.
        if mark and mark is self.ending and mark is self.mark:
            self.cancel()
        return False

    def filter(self, event, *, enter=False, escape=False, undo=None):
        if self.context is None or event is None:
            return False
        marked = self.mark is not None
        if marked and (escape or undo is not None):
            if undo is not None and ranges(self.window)[0] != (0, 0):
                # Native undo closes the typing group and cancels the mark.
                self.window.send(11, 2 + undo, 0, 0, "z")
            self.cancel()
            return True
        self.handled = False
        self.filtering = True
        try:
            consumed = self.context.filter_keypress(event)
        finally:
            self.filtering = False
            self.finish(self.ending)
        if not consumed and not self.handled and enter and marked:
            self.cancel()
        return consumed or self.handled or (enter and marked)

    def place(self, rect, rectangle):
        if self.context and rect and rect != self.cursor:
            self.cursor = rect
            box = rectangle()
            x, y, w, h = map(round, rect)
            box.x, box.y, box.width, box.height = x, y, max(1, w), max(1, h)
            self.context.set_cursor_location(box)
