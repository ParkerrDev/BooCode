#!/usr/bin/env python3
"""Linux host for the offline Kern desktop. Native windows require explicit launch."""
import argparse

from host import HERE, connect
from paint import Painter


def run(scene):
    import gi
    gi.require_version("Gtk", "4.0")
    gi.require_version("Gdk", "4.0")
    from gi.repository import Gdk, Gio, Gtk

    app = Gtk.Application(application_id="app.p3.KernDesktop", flags=Gio.ApplicationFlags.NON_UNIQUE)
    painter = Painter(scene)
    pointer = [0, 0]
    area = Gtk.DrawingArea()
    area.set_focusable(True)
    area.set_size_request(480, 360)

    def dispatch(*event):
        window.send(*event)
        area.queue_draw()
        return True

    def resize(_, width, height):
        if width >= 320 and height >= 240 and window.tree[0].rect[2:] != (width, height):
            dispatch(16, 0, width, height)

    def click(gesture, count, x, y):
        area.grab_focus()
        extend = bool(gesture.get_current_event_state() & Gdk.ModifierType.SHIFT_MASK)
        dispatch(*painter.pointer_event(window, x, y, extend))

    def move(_, x, y):
        pointer[:] = max(0, int(x)), max(0, int(y))

    def scroll(_, dx, dy):
        return bool(dy) and dispatch(17, int(dy < 0), *pointer)

    def key(_, keyval, code, flags):
        shift = int(bool(flags & Gdk.ModifierType.SHIFT_MASK))
        if flags & Gdk.ModifierType.CONTROL_MASK:
            if keyval == Gdk.KEY_a:
                return dispatch(11, 2, 0, 0, "a")
            return False
        if flags & (Gdk.ModifierType.ALT_MASK | Gdk.ModifierType.SUPER_MASK):
            return False
        if shift and keyval == Gdk.KEY_Return:
            return dispatch(15, 1)
        keys = {Gdk.KEY_Left: 0, Gdk.KEY_Right: 1, Gdk.KEY_BackSpace: 6, Gdk.KEY_Delete: 7}
        if keyval in keys:
            return dispatch(keys[keyval], shift)
        char = Gdk.keyval_to_unicode(keyval)
        if 32 <= char <= 126:
            return dispatch(14 if char == 32 else 12, 0, 0, 0, chr(char))
        if char > 126 and chr(char).isprintable():
            return dispatch(14, 0, 0, 0, chr(char))
        return False

    def activate(app):
        shell = Gtk.ApplicationWindow(application=app, title="P3 Code (offline)")
        shell.set_default_size(1420, 900)
        shell.set_child(area)
        shell.present()
        area.grab_focus()

    with connect(scene) as window:
        area.set_draw_func(lambda _, ctx, w, h: painter.draw(ctx, window))
        area.connect("resize", resize)
        press = Gtk.GestureClick()
        press.set_button(1)
        press.connect("pressed", click)
        area.add_controller(press)
        motion = Gtk.EventControllerMotion()
        motion.connect("motion", move)
        area.add_controller(motion)
        wheel = Gtk.EventControllerScroll.new(Gtk.EventControllerScrollFlags.VERTICAL |
                                              Gtk.EventControllerScrollFlags.DISCRETE)
        wheel.connect("scroll", scroll)
        area.add_controller(wheel)
        keyboard = Gtk.EventControllerKey()
        keyboard.connect("key-pressed", key)
        area.add_controller(keyboard)
        app.connect("activate", activate)
        return app.run([])


if __name__ == "__main__":
    names = sorted(p.name.removesuffix(".boxes.kn") for p in (HERE / "reference").glob("*.boxes.kn"))
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scene", choices=names, default="split-black", nargs="?")
    args = parser.parse_args()
    if not (HERE / "build/desktop").is_file():
        parser.error("build the Kern task with kern/desktop/check first")
    raise SystemExit(run(args.scene))
