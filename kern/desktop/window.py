#!/usr/bin/env python3
"""Linux host for the offline Kern desktop. Native windows require explicit launch."""
import argparse
from pathlib import Path
import subprocess

from host import HERE, Workspace, connect
from paint import Painter


def run(scene):
    import gi
    gi.require_version("Gtk", "4.0")
    gi.require_version("Gdk", "4.0")
    from gi.repository import Gdk, Gio, Gtk

    app = Gtk.Application(application_id="app.p3.KernDesktop", flags=Gio.ApplicationFlags.NON_UNIQUE)
    painter = Painter(scene)
    pointer = [0, 0]
    captured = None
    area = Gtk.DrawingArea()
    area.set_focusable(True)
    area.set_size_request(480, 360)

    def dispatch(*event):
        window.send(*event)
        area.queue_draw()
        return True

    def resize(_, width, height):
        if width >= 320 and height >= 240 and window.tree[0].rect[2:] != (width, height):
            cancel()
            dispatch(16, 0, width, height)

    def click(gesture, count, x, y):
        nonlocal captured
        area.grab_focus()
        captured = window.divider(x, y)
        if captured:
            gesture.set_state(Gtk.EventSequenceState.CLAIMED)
            dispatch(21, min(count, 3), int(x), int(y))
            return
        extend = bool(gesture.get_current_event_state() & Gdk.ModifierType.SHIFT_MASK)
        dispatch(*painter.pointer_event(window, x, y, extend))

    def release(_, count, x, y):
        nonlocal captured
        if captured:
            captured = None
            dispatch(23, 0, int(x), int(y))
            area.set_cursor_from_name(window.divider(x, y))

    def cancel(*_):
        nonlocal captured
        if captured:
            captured = None
            dispatch(24)
            area.set_cursor_from_name(None)

    def move(_, x, y):
        area.set_cursor_from_name(captured or window.divider(x, y))
        if captured:
            dispatch(22, 0, int(x), int(y))
        pointer[:] = max(0, int(x)), max(0, int(y))

    def scroll(_, dx, dy):
        return bool(dy) and dispatch(17, int(dy < 0), *pointer)

    def key(_, keyval, code, flags):
        if captured and keyval == Gdk.KEY_Escape:
            cancel()
            return True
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
        title = "P3 Code (read-only snapshot)" if isinstance(scene, Workspace) else "P3 Code (offline)"
        shell = Gtk.ApplicationWindow(application=app, title=title)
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
        press.connect("released", release)
        press.connect("cancel", cancel)
        focus = Gtk.EventControllerFocus()
        focus.connect("leave", cancel)
        area.add_controller(focus)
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
    parser.add_argument("scene", choices=names, nargs="?")
    parser.add_argument("--store", type=Path, help="Open a snapshot of a Kern store's saved panes")
    parser.add_argument("--thread", type=int, action="append", default=[],
                        help="Choose a thread instead of the saved layout. Repeat for up to four panes.")
    args = parser.parse_args()
    if not (HERE / "build/desktop").is_file():
        parser.error("build the Kern task with kern/desktop/check first")
    if args.store and args.scene:
        parser.error("choose either a sample scene or a store")
    if args.thread and not args.store:
        parser.error("--thread requires --store")
    if args.store and not (HERE / "build/store").is_file():
        parser.error("build the store with kern/desktop/check first")
    scene = Workspace(args.store, tuple(args.thread)) if args.store else args.scene or "split-black"
    try:
        raise SystemExit(run(scene))
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.error(str(error))
