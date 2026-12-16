#!/usr/bin/env python3
"""Linux host for the offline Kern desktop. Native windows require explicit launch."""
import argparse
from collections import deque
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, closing
from pathlib import Path
import subprocess

from host import HERE, Display, Workspace, read_calls
from catalog import Catalog
from diagnose import diagnose_report, dismiss_report, open_draft, prompt, reports_page
from harness import Harness
from gtk_ime import InputMethod
from grok_review import DecisionResult, Requests, ReviewButton, decide
from picker import Picker, recovery_hint
from revision import Revision
from rewind import Rewind, RewindPage
from search import Search, SearchPage
from usage import usage_page
import limits
from paint import Painter
from recovery import Autosave, Recovery
from reply import Reply
from delivery_editor import current_editor
from outbox import BUTTONS, Outbox, Schedule, editors, message, programs, refreshed
from queue_page import QueueAction, QueuePage, StaleQueue
from project_form import ProjectForm, ProjectPage, check_format, fields


def replace_workspace(scene, search, state, request, recovery, launch, body):
    if request and request[0] == 6:
        return search.switch(state, request, recovery)
    if launch is not None:
        return Harness(scene).apply(state, launch, recovery)
    return Display(scene, state, request, recovery, body=body)


def run(scene, recovery=None, initial=None, *, limits_snapshot=None, executables=None, create=None,
        grok_review=False):
    import gi
    gi.require_version("Gtk", "4.0")
    gi.require_version("Gdk", "4.0")
    from gi.repository import Gdk, Gio, GLib, Gtk

    app = Gtk.Application(application_id="app.p3.KernDesktop", flags=Gio.ApplicationFlags.NON_UNIQUE)
    painter = Painter(scene)
    pointer = [0, 0]
    captured = None
    editable = isinstance(scene, Workspace) and scene.editable
    busy = False
    schedule = Schedule()
    search = Search(scene)
    rewind = Rewind(search)
    reviews = None
    send_options = dict(preview=True, activity=True, review_ms=60_000 if grok_review else None)
    disabled = False
    pending = deque()
    page = catalog = revision = held_edit = None
    saving_edit = None
    notice_id = 0
    area = Gtk.DrawingArea()
    area.set_focusable(True)
    area.set_size_request(480, 360)
    notice = Gtk.Label()
    notice.add_css_class("osd")
    notice.set_halign(Gtk.Align.CENTER)
    notice.set_valign(Gtk.Align.START)
    notice.set_margin_top(58)
    notice.set_max_width_chars(52)
    notice.set_wrap(True)
    notice.set_can_target(False)
    notice.set_visible(False)

    def dismiss():
        nonlocal notice_id
        notice_id = 0
        notice.set_visible(False)
        return False

    def notify(text):
        nonlocal notice_id
        if notice_id:
            GLib.source_remove(notice_id)
        notice.set_text(text)
        notice.set_visible(True)
        notice_id = GLib.timeout_add(5000, dismiss)

    def composed(changed):
        painter.scrolled.clear()
        if changed and autosave:
            autosave.changed()
        area.queue_draw()

    ime = InputMethod(area, Gtk.IMMulticontext, GLib.idle_add, composed, notify)

    def input_focus(*_):
        shell = area.get_root()
        enabled = editable and not page and area.has_focus() and shell and shell.is_active()
        ime.focus(window if enabled else None)

    def draw(_, ctx, width, height):
        painter.draw(ctx, window)
        if not page and outbox:
            schedule.drawn()
        ime.place(painter.ime_cursor, Gdk.Rectangle)

    def confirm(shell, question, detail, choices, accept, cancelled=None):
        dialog = Gtk.AlertDialog(message=question, detail=detail, modal=True)
        dialog.set_buttons(choices)
        dialog.set_default_button(0)
        dialog.set_cancel_button(0)

        def answered(source, result):
            try:
                choice = source.choose_finish(result)
            except GLib.Error:
                choice = 0
            if choice == 1:
                accept()
            elif cancelled:
                cancelled()

        dialog.choose(shell, None, answered)

    def close_request(shell):
        nonlocal busy
        ime.cancel()
        if busy:
            notify("Wait for the current change to finish before closing.")
            return True
        if page:
            return action(15)
        if autosave:
            def saved(error):
                nonlocal busy
                busy = False
                if pending:
                    resume(error)
                elif error:
                    confirm(shell, "Close without saving the latest edits?",
                            f"{error}\n\nChanges since the last private checkpoint may be lost.",
                            ["Keep editing", "Close anyway"], shell.destroy)
                else:
                    shell.destroy()
            if autosave.saved == autosave.generation:
                return False
            busy = True
            autosave.flush(saved)
            return True
        if editable and (window.action(12)[0] == "draft" or search.parked.dirty):
            confirm(shell, "Discard unsent drafts?", "Closing this window clears unsent text in all panes.",
                    ["Keep editing", "Discard drafts"], shell.destroy)
            return True
        return False

    def failed_change(error):
        # A queued shortcut or deletion might apply to the wrong thread.
        # Offer only newly typed text and leave the original editor intact.
        letters = []
        while pending:
            _, keyval, _, flags = pending.popleft()
            if flags & (Gdk.ModifierType.CONTROL_MASK | Gdk.ModifierType.ALT_MASK |
                        Gdk.ModifierType.SUPER_MASK):
                continue
            char = chr(Gdk.keyval_to_unicode(keyval))
            if char.isprintable():
                letters.append(char)
        if letters:
            confirm(area.get_root(), "Insert the text you typed in the current pane?",
                    f"{error}\n\n{''.join(letters)}", ["Discard new typing", "Insert here"],
                    lambda: dispatch(14, 0, 0, 0, "".join(letters)))
        else:
            notify(str(error))

    def resume(error=None):
        nonlocal busy
        busy = False
        area.set_cursor_from_name(None)
        if error:
            failed_change(error)
        resize(area, area.get_width(), area.get_height())
        area.queue_draw()
        while pending and not busy:
            key(*pending.popleft())

    def show_calls(future, original):
        try:
            data = future.result()
            if window is original:
                window.install_calls(data)
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            resume(error)
        else:
            resume()
        return False

    def quoted(future, request):
        try:
            future.result()
            request.apply(window)
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            request.cancel(window)
            resume(error)
        else:
            painter.scrolled.clear()
            if autosave:
                autosave.changed()
            resume()
        return False

    def show_recovery_hint():
        nonlocal startup_hint
        if startup_hint and not disabled and schedule.can_copy_draft() and not notice.get_visible():
            notify(startup_hint)
        startup_hint = None

    def delivered(future, original, command):
        nonlocal disabled
        try:
            result = future.result()
            if original is not display.window:
                raise ValueError("The workspace changed during delivery. Reopen this private session.")
            attaching = command == "attach"
            grant = None
            if command == "poll":
                result, grant = result
            for update in result if attaching else (result,):
                if update.change:
                    ime.cancel()
                schedule.accept(update, original, grant, command)
                if update.change:
                    painter.scrolled.clear()
                    autosave.changed()
                note = message(update)
                if note:
                    notify(note)
                if update.reopen:
                    disabled = True
            schedule.paint(original, reset=attaching)
            if attaching:
                show_recovery_hint()
            if isinstance(command, QueueAction):
                if command.action == "begin" and result.reason == "editing":
                    source = command.editing(result)
                    opening = worker.submit(QueuePage, scene, source)
                    opening.add_done_callback(lambda f: GLib.idle_add(show_page, f))
                    return False
                if command.action == "amend" and result.reason == "paused":
                    if pending:
                        page.saved(command, result)
                        notify("Saved. You can keep editing this queued prompt.")
                    else:
                        switch_page(None)
                        return False
        except StaleQueue as error:
            notify(str(error))
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            disabled = True
            notify(f"Delivery paused. {error}")
        resume()
        return False

    def delivery(command, slot=0):
        nonlocal busy
        if not outbox or disabled:
            notify("Reopen a private workspace with an enabled provider to send.")
            return True
        original = display.window
        if command in ("withdraw", "pause", "resume"):
            # The existing Edit next button and Escape both address the front.
            try:
                source = schedule.visible(slot)
            except StaleQueue as error:
                notify(str(error))
                return True
            command = source.front().request(command)

        def start(error):
            if error and command not in ("stop", "undo", "poll"):
                if command == "tick":
                    schedule.due.pop(current_editor(original, slot).thread, None)
                    error = f"Send paused. Undo or choose Send now after saving. {error}"
                resume(error)
                return
            if error:
                notify(f"Private drafts could not be saved. {error}")
            if command == "attach":
                future = worker.submit(outbox.attach, original.editors())
            else:
                editor = current_editor(original, slot)
                if command == "poll":
                    future = worker.submit(outbox.poll, editor, schedule.needs_binding(editor.thread))
                else:
                    future = worker.submit(outbox.act, editor, command)
            future.add_done_callback(lambda f: GLib.idle_add(delivered, f, original, command))

        busy = True
        autosave.flush(start)
        return True

    def submitted(future):
        try:
            result = future.result()
        except (OSError, ValueError, subprocess.SubprocessError):
            result = DecisionResult.CLOSED
        if result != DecisionResult.SENT:
            notify("This request is no longer available. No permission was granted.")
        return False

    def decide_request(item, choice):
        future = worker.submit(decide, outbox, item, choice)
        future.add_done_callback(lambda f: GLib.idle_add(submitted, f))

    def delivery_tick():
        if reviews:
            reviews.refresh(outbox is not None and not disabled and not page)
        if not outbox or busy or captured or disabled:
            return True
        # Several simultaneous watches can keep a poll due on every tick.
        if schedule.refresh and not page and not ime.mark:
            schedule.refresh = False
            change_workspace(None, transcript=True)
            return True
        due = schedule.next()
        if due:
            thread, command = due
            for editor in editors(display.window.editors()):
                if editor.thread == thread:
                    return delivery(command, editor.pane)
            schedule.due.pop(thread, None)
            notify("The sending thread left this workspace. Reopen it to check the saved turn.")
        return True

    def first_project(form, request):
        replacement = form.submit(None, request)
        # The workspace exists only after the native preview commits. Session
        # setup is separate so a private directory error cannot repeat init.
        session = None
        try:
            session = create()
            box = Outbox(scene, session, executables, **send_options) if executables else None
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            return replacement, session, None, str(error)
        return replacement, session, box, None

    def save_timer():
        if recovery:
            return Autosave(recovery, worker, GLib, lambda: display.window.editors(), notify,
                            save=outbox.save if outbox else None)
        return None

    def loaded(future, private_saved=False):
        nonlocal display, window, revision, page, recovery, outbox, autosave
        warning = None
        try:
            if display is None:
                replacement, recovery, outbox, warning = future.result()
                autosave = save_timer()
            else:
                replacement = future.result()
            if isinstance(page, SearchPage) and replacement is None:
                switch_page(None)
                return False
            if schedule.current:
                try:
                    schedule.check_layout(replacement.window.editors())
                except (OSError, ValueError, subprocess.SubprocessError):
                    replacement.close()
                    raise
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            if isinstance(page, RewindPage):
                switch_page(None)
                notify(str(error))
            else:
                resume(error)
        else:
            ime.focus(None)
            previous, display = display, replacement
            completed_edit = revision is not None
            diagnosis = page is not None and window.tree[0].key == "reports"
            picked = isinstance(page, Picker)
            searched = isinstance(page, SearchPage)
            rewound = isinstance(page, RewindPage)
            if rewound:
                rewind.close(page)
                page = None
            elif revision or diagnosis or picked or searched or isinstance(page, ProjectPage) or (page and window.tree[0].key == "harness-settings"):
                page.close()
                page = revision = None
            window = display.window
            input_focus()
            if (diagnosis or picked or searched or rewound) and autosave:
                if private_saved:
                    autosave.handoff_snapshot = None
                else:
                    autosave.changed()
            painter.prompts.clear()
            painter.offsets.clear()
            painter.scrolled.clear()
            if previous:
                previous.close()
            notice.set_visible(False)
            if warning:
                service = "Delivery" if recovery else "Private autosave and delivery"
                notify(f"Workspace created. {service} unavailable. {warning}")
            if completed_edit and pending:
                failed_change("The message was saved before this text was typed.")
            if outbox and not disabled:
                delivery("attach")
                return False
            resume()
        return False

    def switch_page(next_page):
        nonlocal window, page
        ime.focus(None)
        previous, page = page, next_page
        window = (page or display).window
        input_focus()
        painter.prompts.clear()
        painter.offsets.clear()
        painter.scrolled.clear()
        notice.set_visible(False)
        if isinstance(previous, SearchPage):
            search.close(previous)
        elif isinstance(previous, RewindPage):
            rewind.close(previous)
        elif previous and previous is not held_edit:
            previous.close()
        resume()

    def show_page(future):
        nonlocal saving_edit
        submitted, saving_edit = saving_edit, None
        try:
            replacement = future.result()
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            resume(error)
        else:
            if submitted is not None and window.record()[1] != submitted:
                replacement.close()
                notify("The earlier text was saved. Save a copy to keep your latest changes.")
                resume()
            else:
                switch_page(replacement)
                if isinstance(replacement, Picker) and replacement.warning:
                    notify(replacement.warning)
        return False

    def bind_account(name, args):
        nonlocal busy
        origin = page
        shell = area.get_root()
        profile = bytes(args[2:]).decode()
        busy = True

        def save(folder=None):
            if page is not origin:
                return resume(ValueError("Choose the profile again."))
            future = worker.submit(origin.bind, name, args, folder)
            future.add_done_callback(lambda done: GLib.idle_add(show_page, done))

        def selected(dialog, result):
            try:
                folder = dialog.select_folder_finish(result).get_path()
            except GLib.Error:
                return resume()
            if not folder:
                return resume(ValueError("Choose a local Codex folder."))
            confirm(shell, f"Link {profile} to this Codex folder?",
                    f"{folder}\n\nP3 will run Codex when you open Usage limits and every five minutes while it stays open. "
                    "You can’t send with this profile while it’s linked.",
                    ["Cancel", "Link folder"], lambda: save(folder), resume)

        if name == "limit-unlink":
            confirm(shell, f"Unlink {profile}?",
                    "P3 will stop checking this folder. Its files and sign-in will stay in place.",
                    ["Cancel", "Unlink"], save, resume)
        else:
            dialog = Gtk.FileDialog(title=f"Choose the Codex folder for {profile}", modal=True)
            dialog.select_folder(shell, None, selected)
        return True

    def save_prompt(future, source, body):
        try:
            future.result()
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            resume(error)
        else:
            if window is source and window.record()[1] == body:
                dispatch(11, 2, 0, 0, "a")
                dispatch(6)
            notify("Saved in Project drafts.")
            resume()
        return False

    def handle_catalog(name, args):
        nonlocal busy, catalog, saving_edit
        if name == "empty":
            notify("Type a prompt before saving it.")
            return True
        if name == "ignore":
            return True
        if name == "back":
            switch_page(None)
            return True
        if name == "cancel":
            if window.action(12)[0] == "draft":
                confirm(area.get_root(), "Discard changes to this draft?", "The saved version will stay in the list.",
                        ["Keep editing", "Discard changes"], lambda: dispatch(32, 0))
            else:
                dispatch(32, 0)
            return True
        if name == "revise":
            return dispatch(32, *args)
        if name == "insert":
            body = window.record(args[0])[1]
            if display.window.action(16, len(body))[0] != "fits":
                notify("This draft will not fit. Shorten the current prompt first.")
                return True
            switch_page(None)
            return dispatch(14, 0, 0, 0, body.decode())
        busy = True
        area.set_cursor_from_name("progress")
        if name == "catalog":
            slot, project, saving = args
            dispatch(29, slot)
            catalog = Catalog(scene, project, window.record(18)[1].decode())
            if saving:
                source = window
                body = window.record()[1]
                future = worker.submit(catalog.request, "save", None, body)
                future.add_done_callback(lambda f: GLib.idle_add(save_prompt, f, source, body))
                return True
            command = ("list",)
        else:
            try:
                command = catalog.change(window, name, *args)
            except ValueError as error:
                resume(error)
                return True
            if name in ("commit", "copy"):
                saving_edit = command[2]
        future = worker.submit(catalog.page, *command)
        future.add_done_callback(lambda f: GLib.idle_add(show_page, f))
        return True

    def change_workspace(request, body=None, *, launch=None, report=None, transcript=False, project=None):
        nonlocal busy
        ime.cancel()
        if schedule.current and (request or report):
            removing = report and len(display.window.scroll) == 4
            if request:
                removing = request[0] in (3, 4, 6) or (request[0] == 5 and len(display.window.scroll) == 4)
            if removing:
                slot = request[1] if request else display.window.active
                if schedule.in_flight(current_editor(display.window, slot).thread):
                    notify("Undo or stop the send before replacing this pane.")
                    return True

        def transition(error):
            if error:
                resume(error)
                return
            if project is not None and display is None:
                future = worker.submit(first_project, page.form, project)
            elif project is not None:
                future = worker.submit(page.form.submit, display.window.handover(), project)
            elif transcript:
                future = worker.submit(refreshed, scene, display.window.handover(), display.window.editors(),
                                       schedule.expanded(display.window))
            elif report is not None:
                future = worker.submit(diagnose_report, scene, display.window, report)
            else:
                state = display.window.handover()
                future = worker.submit(replace_workspace, scene, search, state, request, recovery, launch, body)
            future.add_done_callback(lambda result: GLib.idle_add(loaded, result))

        busy = True
        area.set_cursor_from_name("progress")
        if autosave:
            autosave.flush(transition)
        else:
            transition(None)
        return True

    def handle_message(name, args):
        nonlocal busy, revision, held_edit
        if name in ("message", "inspect"):
            target = Revision(scene, args) if name == "message" else revision
            depth = 0 if name == "message" else args[0]

            def opened(future):
                nonlocal revision, held_edit
                try:
                    replacement = future.result()
                except (OSError, ValueError, subprocess.SubprocessError) as error:
                    resume(error)
                else:
                    if depth and not held_edit:
                        held_edit = page
                    revision = target
                    switch_page(replacement)
                return False

            busy = True
            area.set_cursor_from_name("progress")
            future = worker.submit(target.page, depth)
            future.add_done_callback(lambda f: GLib.idle_add(opened, f))
            return True
        if name == "back" and held_edit:
            prior, held_edit = held_edit, None
            switch_page(prior)
            return True
        if name not in ("apply", "back"):
            return True

        def finish():
            nonlocal revision
            if name == "back":
                revision = None
                switch_page(None)
            else:
                change_workspace(*revision.change(window, *args))

        if (name == "back" or args[0] in (8, 9)) and window.action(12)[0] == "draft":
            detail = "The saved message will stay as it is." if name == "back" else (
                "This will also undo the last saved edit." if args[0] == 8 else
                "This will also redo the last saved edit.")
            confirm(area.get_root(), "Discard your unsaved edit?", detail,
                    ["Keep editing", "Discard edit"], finish)
        else:
            finish()
        return True

    def handle_picker(name, args):
        nonlocal busy
        if name == "assign-provider" and schedule.in_flight(page.thread):
            notify("Undo or stop the send before switching providers.")
            return True

        def submit(error):
            if error:
                resume(error)
                return
            if name == "recover-handoff":
                future = worker.submit(page.recover, display.window.handover(),
                                       display.window.editors(), recovery, args)
            else:
                future = worker.submit(page.apply, display.window.handover(), args, recovery)
            future.add_done_callback(lambda f: GLib.idle_add(loaded, f, name == "recover-handoff"))

        can_copy = (autosave and autosave.saved == autosave.generation and
                    not disabled and schedule.can_copy_draft())
        if name == "recover-handoff" and not can_copy:
            notify("Finish pending edits and sends before copying a draft.")
            return True
        busy = True
        if name in ("assign-provider", "recover-handoff"):
            if autosave:
                autosave.flush(submit)
            else:
                submit(None)
        else:
            snapshot = display.window.editors() if can_copy else None
            future = worker.submit(Picker, scene, args if name == "picker" else page.args, recovery, snapshot)
            future.add_done_callback(lambda f: GLib.idle_add(show_page, f))
        return True

    def handle_search(name, args):
        nonlocal busy
        if name == "back":
            switch_page(None)
            return True
        if name == "move":
            return dispatch(60, *args)
        if name == "open-thread":
            try:
                apply = search.prepare(page, display.window, args, recovery, schedule.in_flight)
            except (OSError, ValueError, subprocess.SubprocessError) as error:
                notify(str(error))
                return True

            def open_result(error):
                if error:
                    resume(error)
                    return
                worker.submit(apply).add_done_callback(lambda f: GLib.idle_add(loaded, f))

            busy = True
            if autosave:
                autosave.flush(open_result)
            else:
                open_result(None)
            return True
        if name in ("find", "lookup"):
            query = None if name == "find" else window.record()[1]
            busy = True
            ime.cancel()
            future = worker.submit(search.load, display.window, args if query is None else page.args, query)
            future.add_done_callback(lambda f: GLib.idle_add(show_page, f))
            return True
        return name != "pass"

    def handle_rewind(name, args):
        nonlocal busy
        if name == "back":
            switch_page(None)
            return True
        if name == "page":
            return dispatch(75, *args)
        if name not in ("rewind", "confirm-rewind"):
            return True
        source = display.window
        thread = args[4 + args[0]] if name == "rewind" else args[0]
        if schedule.in_flight(thread):
            notify("Undo or stop the send before rewinding this thread.")
            return True
        busy = True
        area.set_cursor_from_name("progress")
        if name == "rewind":
            ime.cancel()
            future = worker.submit(rewind.open, source, args)
            future.add_done_callback(lambda f: GLib.idle_add(show_page, f))
            return True

        def publish(error):
            if error:
                switch_page(None)
                notify(str(error))
                return
            future = worker.submit(rewind.confirm, page, source, args, recovery)
            future.add_done_callback(lambda f: GLib.idle_add(loaded, f))

        if autosave:
            autosave.flush(publish)
        else:
            publish(None)
        return True

    def action(shortcut=0, x=0, y=0):
        nonlocal busy
        if not editable:
            return False
        name, args = window.action(shortcut, max(0, int(x)), max(0, int(y)))
        if name == "rewind" or isinstance(page, RewindPage):
            return handle_rewind(name, args)
        if shortcut == 71 and name == "unavailable":
            notify("Rewind needs an idle thread with a completed text turn and no queued prompts.")
            return True
        if name == "find" or isinstance(page, SearchPage):
            return handle_search(name, args)
        if isinstance(page, QueuePage):
            if name == "amend":
                return delivery(page.amendment(), page.source.slot)
            if name == "back":
                if page.changed():
                    confirm(area.get_root(), "Discard this edit?", "The queued prompt will stay unchanged.",
                            ["Keep editing", "Discard edit"], lambda: switch_page(None))
                else:
                    switch_page(None)
            return name != "pass"
        if name == "queued":
            try:
                command = schedule.queued(window, *args)
            except StaleQueue as error:
                notify(str(error))
                return True
            if command:
                return delivery(command, command.source.slot)
            area.queue_draw()
            return True
        if name == "ignore":
            return True
        if name == "new-project":
            busy = True
            future = worker.submit(ProjectForm(scene, args).page)
            future.add_done_callback(lambda f: GLib.idle_add(show_page, f))
            return True
        if isinstance(page, ProjectPage):
            if name == "open-project":
                try:
                    request = fields(window)
                except ValueError as error:
                    notify(str(error))
                    return True
                return change_workspace(None, project=request)
            if name == "back":
                leave = area.get_root().destroy if display is None else lambda: switch_page(None)
                if window.action(12)[0] == "draft":
                    confirm(area.get_root(), "Discard this project form?",
                            "Your folders and conversations will stay unchanged.",
                            ["Keep editing", "Discard form"], leave)
                else:
                    leave()
            return name != "pass"
        if name == "delivery":
            return delivery(BUTTONS[args[0]], args[1])
        if name == "copy-message":
            copy_text(window.record(args[0])[1].decode())
            return True
        if name == "picker" or (isinstance(page, Picker) and name in ("picker-reload", "assign-provider", "recover-handoff")):
            return handle_picker(name, args)
        if name == "limits":
            busy = True
            future = worker.submit(limits.limits_page, scene, limits_snapshot)
            future.add_done_callback(lambda f: GLib.idle_add(show_page, f))
            return True
        if (name in ("limit-link", "limit-unlink") and isinstance(page, limits.LimitsPage)
                and page.batch):
            return bind_account(name, args)
        if name in ("limit-add", "limit-show", "limit-hide") and isinstance(page, limits.LimitsPage):
            busy = True
            body = window.record()[1] if name == "limit-add" else b""
            future = worker.submit(page.change, name, args, body)
            future.add_done_callback(lambda f: GLib.idle_add(show_page, f))
            return True
        if name in ("limit-review", "limit-confirm"):
            name, args = limits.unavailable(window, *args)
        if name == "usage":
            busy = True
            future = worker.submit(usage_page, scene, *args)
            future.add_done_callback(lambda f: GLib.idle_add(show_page, f))
            return True
        if name in ("reports", "dismiss-report"):
            busy = True
            area.set_cursor_from_name("progress")
            if name == "dismiss-report":
                future = worker.submit(dismiss_report, scene, args)
            else:
                future = worker.submit(reports_page, scene)
            future.add_done_callback(lambda f: GLib.idle_add(show_page, f))
            return True
        if name == "reply-tools":
            busy = True
            original = window
            area.set_cursor_from_name("progress")
            future = worker.submit(read_calls, scene, args)
            future.add_done_callback(lambda f: GLib.idle_add(show_calls, f, original))
            return True
        if name == "diagnose":
            return change_workspace(None, report=args)
        if name == "redraw":
            return dispatch(16, 0, *map(int, window.tree[0].rect[2:]))
        if revision or name == "message":
            return handle_message(name, args)
        if name == "harness":
            busy = True
            area.set_cursor_from_name("progress")
            future = worker.submit(Harness(scene).page)
            future.add_done_callback(lambda f: GLib.idle_add(show_page, f))
            return True
        if name == "set-harness":
            return change_workspace(None, launch=args)
        if page or name in ("catalog", "empty"):
            return handle_catalog(name, args)
        if name == "pass":
            if shortcut == 0:
                request = Reply.pick(scene, window, x, y)
                if request:
                    busy = True
                    future = worker.submit(request.check)
                    future.add_done_callback(lambda f: GLib.idle_add(quoted, f, request))
                    return True
            return False
        if name == "focus":
            return dispatch(29, *args)
        if name in ("change", "reload"):
            return change_workspace(args if name == "change" else None)
        notify({"draft": "This pane has an unsent draft. Clear it before replacing the pane.",
                "full": "Close a pane to open another.",
                "last": "Keep at least one pane open.",
                "missing": "That pane is not open."}[name])
        return True

    def dispatch(*event):
        if event[0] != 17:
            ime.cancel()
        if event[0] not in (16, 17):
            painter.scrolled.clear()
        window.send(*event)
        if autosave and not page and event[0] in (0, 1, 2, 3, 4, 5, 6, 7, 11, 12, 14, 15, 19, 20, 35, 38, 39):
            autosave.changed()
        area.queue_draw()
        return True

    def resize(_, width, height):
        if not busy and width >= 320 and height >= 240 and window.tree[0].rect[2:] != (width, height):
            cancel()
            dispatch(16, 0, width, height)

    def click(gesture, count, x, y):
        nonlocal captured
        if busy or (count > 1 and isinstance(page, (Picker, RewindPage))):
            return
        ime.cancel()
        area.grab_focus()
        captured = window.divider(x, y)
        if captured:
            gesture.set_state(Gtk.EventSequenceState.CLAIMED)
            dispatch(21, min(count, 3), int(x), int(y))
            return
        extend = bool(gesture.get_current_event_state() & Gdk.ModifierType.SHIFT_MASK)
        event = painter.pointer_event(window, x, y, extend)
        if event[0] != 13 or not action(0, x, y):
            dispatch(*event)
            if count == 2 and event[0] in (19, 38):
                editor_action(35, 0)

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
        if busy:
            return
        area.set_cursor_from_name(captured or window.divider(x, y))
        if captured:
            dispatch(22, 0, int(x), int(y))
        pointer[:] = max(0, int(x)), max(0, int(y))

    def scroll(_, dx, dy):
        if busy or not dy:
            return False
        if isinstance(page, SearchPage):
            return action(63 if dy < 0 else 64)
        if isinstance(page, RewindPage):
            return dispatch(75, 1 if dy < 0 else 2)
        if painter.wheel(window, *pointer, dy):
            area.queue_draw()
            return True
        return dispatch(17, int(dy < 0), *pointer)

    def copy_text(text):
        if not text:
            return False
        area.get_clipboard().set(text)
        notify("Copied")
        return True

    def paste_text():
        target, frame = window, window.tree

        def received(clipboard, result):
            try:
                text = clipboard.read_text_finish(result)
            except GLib.Error as error:
                notify(str(error))
                return
            if not text:
                return
            result = "changed" if busy or window is not target else target.paste_target(frame, len(text.encode()))
            if result == "changed":
                notify("The editor changed. Paste again at the current selection.")
            elif result == "limit":
                notify("This text will not fit. Paste a shorter selection.")
            else:
                dispatch(14, 0, 0, 0, text)

        area.get_clipboard().read_text_async(None, received)
        return True

    def editor_action(keycode, mods):
        dispatch(keycode, mods)
        _, (warning,) = window.action(19)
        if warning:
            notify({1: "Word navigation supports up to 64 KiB of text.",
                    2: "Install the word dictionary to move between these words.",
                    3: "This edit exceeds the window text limit.",
                    4: "Line navigation is unavailable for this text."}[warning])
        return True

    def key(event, keyval, code, flags):
        # The saved version may change while the writer is running.
        # Apply new typing to the same editor, never to the returned list.
        control = flags & (Gdk.ModifierType.CONTROL_MASK | Gdk.ModifierType.ALT_MASK |
                           Gdk.ModifierType.SUPER_MASK)
        if isinstance(page, RewindPage):
            if not busy and not control:
                if keyval == Gdk.KEY_Escape:
                    return action(15)
                if keyval in (Gdk.KEY_Page_Up, Gdk.KEY_Page_Down):
                    return dispatch(75, 1 if keyval == Gdk.KEY_Page_Up else 2)
            return True
        editing = saving_edit is not None and keyval != Gdk.KEY_Escape and (
            not control or (keyval == Gdk.KEY_a and control == Gdk.ModifierType.CONTROL_MASK))
        # Some Wayland keymaps report a lowercase symbol even with Shift held.
        letter = Gdk.keyval_to_lower(keyval)
        queue_key = None
        if outbox and control == Gdk.ModifierType.CONTROL_MASK and not page and not captured:
            if flags & Gdk.ModifierType.SHIFT_MASK:
                queue_key = {Gdk.KEY_j: 66, Gdk.KEY_Up: 67, Gdk.KEY_Down: 68, Gdk.KEY_e: 70}.get(letter)
            else:
                queue_key = {Gdk.KEY_j: 65, Gdk.KEY_e: 69}.get(letter)
        if busy and not editing:
            if (queue_key or (outbox and not page and keyval == Gdk.KEY_Escape)
                    or (isinstance(page, QueuePage) and control and keyval == Gdk.KEY_s)):
                notify("Wait for the queue to update before trying again.")
                return True
            if ((outbox or isinstance(page, SearchPage)) and keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter)
                    and not flags & Gdk.ModifierType.SHIFT_MASK):
                notify("Wait for this change to finish, then press Enter again.")
                return True
            if len(pending) < 256:
                pending.append((event, keyval, code, flags))
            else:
                notify("Input paused while the workspace is busy.")
            return True
        if not captured and ime.context:
            undo = None
            if control == Gdk.ModifierType.CONTROL_MASK and keyval in (Gdk.KEY_z, Gdk.KEY_Z):
                undo = bool(flags & Gdk.ModifierType.SHIFT_MASK)
            if ime.filter(event, enter=keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter),
                          escape=keyval == Gdk.KEY_Escape, undo=undo):
                return True
            if ime.mark and not event.is_modifier():
                ime.cancel()
                return True
        if page and window.tree[0].key == "harness-settings" and keyval != Gdk.KEY_Escape:
            if control != Gdk.ModifierType.CONTROL_MASK or keyval not in (
                    Gdk.KEY_h, Gdk.KEY_r, Gdk.KEY_1, Gdk.KEY_2, Gdk.KEY_q):
                return True
        if page and window.tree[0].key == "reports" and keyval != Gdk.KEY_Escape:
            if control != Gdk.ModifierType.CONTROL_MASK or keyval not in (Gdk.KEY_i, Gdk.KEY_r, Gdk.KEY_q):
                return True
        if captured and keyval == Gdk.KEY_Escape:
            cancel()
            return True
        if page and keyval == Gdk.KEY_Escape:
            return action(15)
        shift = int(bool(flags & Gdk.ModifierType.SHIFT_MASK))
        if flags & (Gdk.ModifierType.ALT_MASK | Gdk.ModifierType.SUPER_MASK):
            return False
        if queue_key:
            return action(queue_key)
        if isinstance(page, SearchPage) and not control:
            movement = {Gdk.KEY_Up: 61, Gdk.KEY_Down: 62, Gdk.KEY_Page_Up: 63, Gdk.KEY_Page_Down: 64,
                        Gdk.KEY_Return: 18, Gdk.KEY_KP_Enter: 18}
            if keyval in movement:
                return action(movement[keyval])
        if isinstance(page, QueuePage) and keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter):
            return action(13) if control else dispatch(15, 1)
        if isinstance(page, ProjectPage):
            if keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter):
                if control:
                    return action(13)
                return dispatch(29, 2) if window.active == 1 else dispatch(15, 1)
            if not control and keyval in (Gdk.KEY_Tab, Gdk.KEY_ISO_Left_Tab):
                return dispatch(29, 3 - window.active)
        if isinstance(page, Picker):
            if control == Gdk.ModifierType.CONTROL_MASK and keyval == Gdk.KEY_r:
                return action(7)
            if control == Gdk.ModifierType.CONTROL_MASK and keyval in (Gdk.KEY_m, Gdk.KEY_q):
                return action(50)
            return True
        if page and window.tree[0].key == "limits":
            if control == Gdk.ModifierType.CONTROL_MASK:
                if keyval == Gdk.KEY_q:
                    area.get_root().close()
                if keyval == Gdk.KEY_l:
                    return action(76)
                if keyval == Gdk.KEY_r:
                    return action(7)
            return True
        if page and window.tree[0].key == "usage":
            if flags & Gdk.ModifierType.CONTROL_MASK:
                if keyval == Gdk.KEY_q:
                    area.get_root().close()
                if keyval == Gdk.KEY_u:
                    return action(85)
            return True
        if flags & Gdk.ModifierType.CONTROL_MASK:
            if keyval in (Gdk.KEY_c, Gdk.KEY_x):
                if copy_text(window.selection()) and keyval == Gdk.KEY_x and not held_edit:
                    return dispatch(6)
                return True
            if keyval == Gdk.KEY_v:
                return not held_edit and paste_text()
            word_keys = {Gdk.KEY_Left: 0, Gdk.KEY_Right: 1, Gdk.KEY_BackSpace: 6, Gdk.KEY_Delete: 7}
            if keyval in word_keys:
                return editor_action(word_keys[keyval], 10 + shift)
            if keyval in (Gdk.KEY_Home, Gdk.KEY_End):
                return editor_action(4 if keyval == Gdk.KEY_Home else 5, 10 + shift)
            if keyval in (Gdk.KEY_z, Gdk.KEY_Z):
                return dispatch(11, 2 + shift, 0, 0, "z")
            if keyval == Gdk.KEY_a:
                return dispatch(11, 2, 0, 0, "a")
            if editable and not captured:
                if reviews and not page and not shift and keyval == Gdk.KEY_g:
                    reviews.open()
                    return True
                if shift and letter == Gdk.KEY_f and (not page or isinstance(page, SearchPage)):
                    return action(60)
                if shift and letter == Gdk.KEY_r and not page:
                    return action(71)
                if shift:
                    return letter == Gdk.KEY_t and action(2)
                if keyval == Gdk.KEY_q:
                    area.get_root().close()
                    return True
                keys = {Gdk.KEY_t: 1, Gdk.KEY_w: 3, Gdk.KEY_n: 4, Gdk.KEY_r: 7, Gdk.KEY_o: 79, Gdk.KEY_m: 50,
                        Gdk.KEY_s: 13, Gdk.KEY_p: 14, Gdk.KEY_u: 85, Gdk.KEY_h: 72, Gdk.KEY_i: 73, Gdk.KEY_l: 76,
                        Gdk.KEY_1: 8, Gdk.KEY_2: 9, Gdk.KEY_3: 10, Gdk.KEY_4: 11}
                return keyval in keys and action(keys[keyval])
            return False
        if not shift and page and keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter):
            return action(18)
        if outbox and not page and not shift and not captured:
            if keyval in (Gdk.KEY_Return, Gdk.KEY_KP_Enter):
                return delivery("submit", window.active)
            if keyval == Gdk.KEY_Escape:
                command = schedule.escape(current_editor(window, window.active).thread)
                if command:
                    return delivery(command, window.active)
        if shift and keyval == Gdk.KEY_Return:
            return dispatch(15, 1)
        visual = {Gdk.KEY_Up: 2, Gdk.KEY_Down: 3, Gdk.KEY_Home: 4, Gdk.KEY_End: 5}
        if keyval in visual:
            return editor_action(visual[keyval], shift)
        keys = {Gdk.KEY_Left: 0, Gdk.KEY_Right: 1, Gdk.KEY_BackSpace: 6, Gdk.KEY_Delete: 7}
        if keyval in keys:
            return dispatch(keys[keyval], shift)
        char = Gdk.keyval_to_unicode(keyval)
        if 32 <= char <= 126:
            return dispatch(12, 0, 0, 0, chr(char))
        if char > 126 and chr(char).isprintable():
            return dispatch(12, 0, 0, 0, chr(char))
        return False

    def collect_limits():
        nonlocal busy
        if busy or captured or not isinstance(page, limits.LimitsPage) or not page.batch:
            return True
        if not page.batch.ready() or window.tree[0].key != "limits":
            return True
        name, position = window.action(79)
        if name == "limit-at":
            busy = True
            job = worker.submit(page.refreshed, position)
            job.add_done_callback(lambda done: GLib.idle_add(show_page, done))
        return True

    def limits_tick():
        if not busy and page and window.tree[0].key == "limits" and limits.tick(window)[0] == "redraw":
            dispatch(16, 0, *map(int, window.tree[0].rect[2:]))
        return True

    def activate(app):
        nonlocal reviews
        title = "P3 Code (read-only snapshot)" if isinstance(scene, Workspace) else "P3 Code (offline)"
        if editable:
            title = "P3 Code (local workspace)"
        if recovery:
            title = f"P3 Code (local workspace, private session {recovery.slot})"
        shell = Gtk.ApplicationWindow(application=app, title=title)
        shell.connect("close-request", close_request)
        shell.connect("notify::is-active", input_focus)
        shell.set_default_size(1420, 900)
        overlay = Gtk.Overlay()
        overlay.set_child(area)
        overlay.add_overlay(notice)
        if grok_review:
            reviews = ReviewButton(overlay, Requests(schedule, decide_request))
        shell.set_child(overlay)
        shell.present()
        area.grab_focus()
        if not outbox:
            show_recovery_hint()

    with ThreadPoolExecutor(max_workers=1) as worker:
        if create is not None:
            display = None
            page = ProjectForm(scene, None).page()
            window = page.window
        else:
            display = Display(scene, recovery=recovery) if initial is None else open_draft(scene, recovery, initial)
            window = display.window
        outbox = None
        if executables and display:
            try:
                outbox = worker.submit(Outbox, scene, recovery, executables, **send_options).result()
            except (ValueError, OSError, subprocess.SubprocessError):
                display.close()
                raise
        autosave = save_timer()
        startup_hint = None
        if recovery and display and initial is None:
            try:
                initial_editors = window.editors()
                startup_hint = worker.submit(recovery_hint, scene, recovery, initial_editors).result()
                if startup_hint:
                    autosave.handoff_snapshot = initial_editors
                del initial_editors
            except (OSError, ValueError, subprocess.SubprocessError) as error:
                startup_hint = f"Could not check the private handoff. {error}"
        if autosave and initial is not None:
            autosave.changed()
        area.set_draw_func(draw)
        area.connect("resize", resize)
        press = Gtk.GestureClick()
        press.set_button(1)
        press.connect("pressed", click)
        press.connect("released", release)
        press.connect("cancel", cancel)
        focus = Gtk.EventControllerFocus()
        focus.connect("enter", input_focus)
        focus.connect("leave", lambda *_: ime.focus(None))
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
        keyboard.connect("key-pressed", lambda ctl, *args: key(ctl.get_current_event(), *args))
        keyboard.connect("key-released", lambda ctl, *_: not busy and not captured and
                         ime.filter(ctl.get_current_event()))
        area.add_controller(keyboard)
        app.connect("activate", activate)
        clock_id = GLib.timeout_add_seconds(30, limits_tick)
        reading_id = GLib.timeout_add(300, collect_limits) if isinstance(limits_snapshot, limits.Live) else None
        delivery_id = GLib.timeout_add(50, delivery_tick) if executables else None
        try:
            if outbox:
                delivery("attach")
            return app.run([])
        finally:
            ime.focus(None)
            if reviews:
                reviews.close()
            GLib.source_remove(clock_id)
            if reading_id:
                GLib.source_remove(reading_id)
            if delivery_id:
                GLib.source_remove(delivery_id)
            if autosave:
                autosave.cancel()
            if outbox:
                worker.submit(outbox.close).result()
            if held_edit:
                held_edit.close()
            if page:
                page.close()
            if display:
                display.close()


if __name__ == "__main__":
    names = sorted(p.name.removesuffix(".boxes.kn") for p in (HERE / "reference").glob("*.boxes.kn"))
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("scene", choices=names, nargs="?")
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--store", type=Path, help="Open a read-only snapshot of a Kern store")
    modes.add_argument("--workspace", type=Path, help="Open saved panes with local layout and branch writes")
    modes.add_argument("--new-workspace", type=Path, help="Choose the first project for a new local store")
    readings = parser.add_mutually_exclusive_group()
    readings.add_argument("--limits-snapshot", type=Path, help="Explicit local limits tables for Ctrl+L")
    readings.add_argument("--limits-codex", type=Path, metavar="EXECUTABLE",
                          help="Trust this absolute Codex executable and linked folders to check usage on Ctrl+L")
    readings.add_argument("--limits-report", nargs=5, action="append",
                          metavar=("NAME", "ENABLED", "SIGNED_IN", "SELECTOR", "FILE"),
                          help="Read one nonsecret offline report on Ctrl+L or reload. Repeat for each account.")
    parser.add_argument("--delivery", action="append", default=[], metavar="NAME=/PATH",
                        help="Enable text delivery via this explicit Claude, Codex, Grok or OpenCode executable")
    parser.add_argument("--review-grok", action="store_true",
                        help="Offer single-use Grok permission reviews during explicitly enabled delivery")
    parser.add_argument("--recovery", type=Path, help="Keep private drafts in a separate local directory")
    parser.add_argument("--slot", type=int, choices=range(1, 17), help="Reopen a specific private session")
    parser.add_argument("--thread", type=int, action="append", default=[],
                        help="Choose a thread instead of the saved layout. Repeat for up to four panes.")
    crash = parser.add_mutually_exclusive_group()
    crash.add_argument("--diagnose-report", metavar="ID", help="Draft a diagnosis for a local crash report")
    crash.add_argument("--diagnose", nargs=argparse.REMAINDER, metavar="FACT",
                       help="Draft a diagnosis from PID [PROCESS BINARY SIGNAL]. Put this option last.")
    args = parser.parse_args()
    if not (HERE / "build/desktop").is_file():
        parser.error("build the Kern task with kern/desktop/check first")
    writable = args.workspace or args.new_workspace
    directory = args.store or writable
    if directory and args.scene:
        parser.error("choose either a sample scene or a store")
    if args.thread and not args.store:
        parser.error("--thread requires --store")
    if (args.limits_snapshot or args.limits_report or args.limits_codex or args.recovery) and not writable:
        parser.error("usage readings and recovery require --workspace or --new-workspace")
    if args.delivery and not args.recovery:
        parser.error("--delivery requires a writable workspace and --recovery")
    diagnose = args.diagnose is not None or args.diagnose_report is not None
    if diagnose and not args.workspace:
        parser.error("diagnosis requires --workspace")
    if args.slot and not args.recovery:
        parser.error("--slot requires --recovery")
    if directory and not (HERE / "build/store").is_file():
        parser.error("build the store with kern/desktop/check first")
    scene = (Workspace(directory.absolute(), tuple(args.thread), bool(writable))
             if directory else args.scene or "split-black")
    if args.store or args.workspace:
        try:
            check_format(scene)
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            parser.exit(2, f"P3 Code: {error}\n")
    try:
        readings = (limits.Reports(tuple(map(tuple, args.limits_report)))
                    if args.limits_report else args.limits_snapshot)
        enabled = programs(args.delivery)
        if args.review_grok and "Grok" not in enabled:
            parser.error("--review-grok requires --delivery Grok=/absolute/path")
        initial = prompt(scene, args.diagnose, args.diagnose_report) if diagnose else None
        with ExitStack() as leases:
            if args.limits_codex:
                readings = leases.enter_context(closing(limits.Live(args.limits_codex)))

            def open_session():
                if args.recovery:
                    recovery = Recovery(scene, args.recovery, args.slot or 0, opening=not args.new_workspace)
                    return leases.enter_context(closing(recovery))
                return None

            create = open_session if args.new_workspace else None
            session = None if create else open_session()
            raise SystemExit(run(scene, session, initial, limits_snapshot=readings,
                                 executables=enabled, create=create, grok_review=args.review_grok))
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.error(str(error))
