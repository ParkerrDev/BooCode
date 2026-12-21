#!/usr/bin/env python3
"""Linux host for the offline Kern desktop. Native windows require explicit launch."""
import os
import sys
from collections import deque, namedtuple
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, closing
from pathlib import Path
import subprocess

from host import DOCUMENT_ACTIONS, HERE, Display, Workspace, deferred_text, read_calls, keyboard_router, keyboard_signal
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
from outbox import BUTTONS, Outbox, Schedule, message, refreshed
from queue_page import QueueAction, QueuePage, StaleQueue
from project_form import ProjectForm, ProjectPage, check_format, fields


def replace_workspace(scene, search, state, request, recovery, launch, body):
    if request and request[0] == 6:
        return search.switch(state, request, recovery)
    if launch is not None:
        return Harness(scene).apply(state, launch, recovery)
    return Display(scene, state, request, recovery, body=body)


def run(scene, recovery=None, initial=None, *, limits_snapshot=None, executables=None, create=None,
        grok_review=False, on_task=None, tasks_read_only=False, on_link_hover=None,
        on_image=None, images=None, image_keys=None, block_keys=None):
    if on_image is not None and not callable(on_image):
        raise TypeError("on_image must be callable")
    import gi
    gi.require_version("Gtk", "4.0")
    gi.require_version("Gdk", "4.0")
    from gi.repository import Gdk, Gio, GLib, Gtk

    app = Gtk.Application(application_id="app.p3.KernDesktop", flags=Gio.ApplicationFlags.NON_UNIQUE)
    painter = Painter(scene)
    pointer = [0, 0]
    link_point = None
    link_pending = False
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
        if changed and autosave:
            autosave.changed()
        area.queue_draw()

    def input_focus(*_):
        shell = area.get_root()
        if not (shell and shell.is_active()):
            if captured == "grabbing":
                cancel()
            else:
                keyboard_signal(route_key)
        enabled = editable and not page and area.has_focus() and shell and shell.is_active()
        ime.focus(window if enabled else None)

    def draw(_, ctx, width, height):
        new_frame = painter.link_tree is not window.tree
        painter.draw(ctx, window)
        if not busy and (new_frame or link_pending) and (link_point is not None or window.hovering_link):
            GLib.idle_add(refresh_link, window.tree)
        if window.color_tasks or window.exiting_tasks or window.entering_tasks:
            start_motion()
        if not page and outbox:
            schedule.drawn(window)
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
        text = deferred_text(route_key, pending, Gdk.keyval_to_unicode)
        if not text:
            notify(str(error))
            return
        target, frame = window, window.tree

        def insert():
            result = "changed" if busy or ime.mark or target is not window else target.paste(frame, text)
            if result == "inserted":
                if autosave and not page:
                    autosave.changed()
                area.queue_draw()
            elif result == "changed":
                notify("The editor changed. The queued text was not inserted.")
            else:
                notify("The queued text does not fit in this editor.")

        confirm(area.get_root(), "Insert the text you typed in the current pane?",
                f"{error}\n\n{text}", ["Discard new typing", "Insert here"], insert)

    def resume(error=None):
        nonlocal busy
        busy = False
        area.set_cursor_from_name(None)
        resize(area, area.get_width(), area.get_height())
        if error:
            failed_change(error)
        area.queue_draw()
        while pending and not busy:
            key(*pending.popleft(), replay=True)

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
                schedule.accept(update, original, grant)
                if update.change:
                    autosave.changed()
                note = message(update)
                if note:
                    notify(note)
                if update.reopen:
                    disabled = True
            if attaching:
                schedule.bind_renderer(original)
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
            nonlocal disabled
            if error and command not in ("stop", "undo", "poll"):
                if command == "tick":
                    try:
                        schedule.cancel_tick(original)
                    except (OSError, ValueError, subprocess.SubprocessError) as timer_error:
                        disabled = True
                        resume(f"Delivery paused. {timer_error}")
                        return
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
        due = schedule.next(display.window)
        if due:
            return delivery(*due)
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

    def install_markdown(target):
        if block_keys:
            target.markdown_block_keys(block_keys)
        if images is not None:
            for source, (width, height, rgba) in images.items():
                key = image_keys.get(source) if image_keys is not None else None
                target.markdown_image(source, width, height, rgba, key=key)

    def loaded(future, private_saved=False, linked=False):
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
            try:
                install_markdown(replacement.window)
                if schedule.current:
                    schedule.check_layout(replacement.window)
            except (OSError, TypeError, ValueError, subprocess.SubprocessError):
                replacement.close()
                raise
        except (OSError, TypeError, ValueError, subprocess.SubprocessError) as error:
            if isinstance(page, RewindPage):
                switch_page(None)
                notify(str(error))
            else:
                resume(error)
        else:
            ime.focus(None)
            painter.link_motion(window, None, on_link_hover)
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
            if (diagnosis or picked or searched or rewound or linked) and autosave:
                if private_saved:
                    autosave.handoff_snapshot = None
                else:
                    autosave.changed()
            painter.prompts.clear()
            window.viewport(0)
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
        if captured == "grabbing":
            cancel()
        if window.tracks_titles or window.tracks_rows or window.tracks_tasks or window.tracks_bars:
            window.table_motion(None, 100000)
        if window.link_focus or window.picture_focus:
            task_action("cancel")
        painter.link_motion(window, None, on_link_hover)
        previous, page = page, next_page
        window = (page or display).window
        input_focus()
        painter.prompts.clear()
        window.viewport(0)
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

    def change_workspace(request, body=None, *, launch=None, report=None, transcript=False, project=None, linked=False):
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
            future.add_done_callback(lambda result: GLib.idle_add(loaded, result, False, linked))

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
        window.send(*event)
        if autosave and not page and event[0] in (0, 1, 2, 3, 4, 5, 6, 7, 11, 12, 14, 15, 19, 20, 35, 38, 39):
            autosave.changed()
        area.queue_draw()
        return True

    def resize(_, width, height):
        if not busy and width >= 320 and height >= 240 and window.tree[0].rect[2:] != (width, height):
            cancel()
            dispatch(16, 0, width, height)

    def pointer_page():
        if isinstance(page, SearchPage):
            return 1
        if isinstance(page, RewindPage):
            return 2
        return 3 if isinstance(page, Picker) else 0

    def follow_link(url, thread):
        nonlocal busy
        if not thread:
            area.get_clipboard().set(url)
            notify("Link copied")
            return
        if page:
            notify("Return to the conversation before opening a thread.")
            return

        def resolved(future):
            nonlocal busy
            busy = False
            try:
                request = future.result()
            except (OSError, ValueError, subprocess.SubprocessError) as error:
                resume(error)
                return False
            if request[0] == 29:
                dispatch(*request)
            else:
                change_workspace(request, linked=True)
            if not busy:
                resume()
            return False

        panes = window.action(60)
        busy = True
        worker.submit(search.linked, panes, url, thread).add_done_callback(
            lambda f: GLib.idle_add(resolved, f))

    def task_action(action, x=0, y=0):
        if page:
            return False
        previous = window.commands
        prior_link = window.link_focus
        handled = window.task_event(action, on_task, x, y, read_only=tasks_read_only,
                                    on_link=follow_link if window.tracks_links else None, on_image=on_image)
        if previous is not window.commands or prior_link != window.link_focus:
            area.queue_draw()
        return handled

    def bar_pointer(action, x=0, y=0):
        before = window.commands
        handled = window.table_bar_pointer(action, x, y)
        if window.commands is not before:
            area.queue_draw()
        if handled and window.tracks_bars:
            start_motion()
        return handled

    def click(gesture, count, x, y):
        nonlocal captured
        if captured == "grabbing":
            return
        if not busy and not captured and window.tracks_bars and bar_pointer("press", x, y):
            captured = "grabbing"
            gesture.set_state(Gtk.EventSequenceState.CLAIMED)
            area.grab_focus()
            area.set_cursor_from_name(captured)
            link_feedback(None)
            return
        if window.tracks_titles:
            hover(None)
        if busy:
            return
        if window.link_focus or window.picture_focus:
            task_action("cancel")
        kind = pointer_page()
        if kind < 2 or count == 1:
            ime.cancel()
            area.grab_focus()
        extend = bool(gesture.get_current_event_state() & Gdk.ModifierType.SHIFT_MASK)
        link = painter.link_at(window, x, y) if count == 1 and not extend else None
        if link is not None:
            task_action("cancel")
            return follow_link(*link)
        if count == 1 and not extend and task_action("down", x, y):
            gesture.set_state(Gtk.EventSequenceState.CLAIMED)
            return
        event, extra = painter.press(window, x, y, extend, count, kind)
        if not event[0]:
            return
        captured = None
        if event[0] == 21:
            captured = (None, "col-resize", "row-resize")[extra]
            gesture.set_state(Gtk.EventSequenceState.CLAIMED)
            return dispatch(*event)
        if event[0] != 13 or not action(0, x, y):
            dispatch(*event)
            if extra:
                editor_action(35, 0)

    def release(_, count, x, y):
        nonlocal captured
        if captured == "grabbing":
            captured = None
            bar_pointer("release", x, y)
            hover((x, y))
            area.set_cursor_from_name(None)
            return
        if not captured and not page and (window.picture_focus or (on_task is not None and window.task_focus)):
            task_action("cancel" if busy else "up", x, y)
        if captured:
            captured = None
            dispatch(23, 0, int(x), int(y))
            area.set_cursor_from_name(window.cursor(x, y, tasks=editable_tasks(), images=actionable_images()))

    def cancel(*_):
        nonlocal captured
        keyboard_signal(route_key)
        if captured == "grabbing":
            captured = None
            bar_pointer("cancel")
            hover(None)
            area.set_cursor_from_name(None)
            return
        task_action("cancel")
        if captured:
            captured = None
            dispatch(24)
            area.set_cursor_from_name(None)

    hover_tick = None
    hover_time = 0
    hover_leave = False

    def actionable_images():
        return on_image is not None and window.tracks_images and not page

    def editable_tasks():
        return on_task is not None and not tasks_read_only and not page

    def advance_hover(*_):
        nonlocal hover_tick, hover_time, hover_leave
        if busy:
            return True
        now = GLib.get_monotonic_time()
        changed, pending = window.table_motion(None if hover_leave else ..., now-hover_time,
                                               tasks=editable_tasks())
        hover_leave = False
        hover_time = now
        if changed:
            area.queue_draw()
        if not pending:
            hover_tick = None
        return pending

    def hover(point):
        nonlocal hover_tick, hover_time, hover_leave
        if not (window.tracks_titles or window.tracks_rows or window.tracks_bars
                or (window.tracks_tasks and editable_tasks())):
            return
        hover_leave = busy and point is None
        if busy:
            pending = hover_leave
        else:
            changed, pending = window.table_motion(point, tasks=editable_tasks())
            if changed:
                area.queue_draw()
        if pending:
            start_motion()

    def start_motion():
        nonlocal hover_tick, hover_time
        if hover_tick is None:
            hover_time = GLib.get_monotonic_time()
            hover_tick = area.add_tick_callback(advance_hover)

    def link_feedback(point):
        nonlocal link_pending
        link_pending = False
        previous = painter.hover_node, painter.hover_index
        active = painter.link_motion(window, point, on_link_hover)
        if previous[0] is not painter.hover_node or previous[1] != painter.hover_index:
            area.queue_draw()
        return active

    def refresh_link(tree):
        if not busy and tree is window.tree and painter.link_tree is tree:
            active = link_feedback(None if captured else link_point)
            if link_point is not None and not captured:
                area.set_cursor_from_name("pointer" if active else window.cursor(*link_point, tasks=editable_tasks(), images=actionable_images()))
        return False

    def leave_links(*_):
        nonlocal link_point, link_pending
        link_point = None
        link_pending = busy and window.hovering_link
        if not busy:
            link_feedback(None)
        hover(None)

    def move(_, x, y):
        nonlocal link_point, link_pending
        link_point = (x, y)
        if busy:
            link_pending = True
            return
        if captured == "grabbing":
            bar_pointer("move", x, y)
            pointer[:] = max(0, int(x)), max(0, int(y))
            return
        point = None if captured else link_point
        hover(point)
        active = link_feedback(point)
        area.set_cursor_from_name(captured or ("pointer" if active else window.cursor(x, y, tasks=editable_tasks(), images=actionable_images())))
        if captured:
            dispatch(22, 0, int(x), int(y))
        pointer[:] = max(0, int(x)), max(0, int(y))

    def scroll(controller, dx, dy):
        if busy:
            return False
        if captured == "grabbing":
            return True
        if not dx and controller.get_current_event_state() & Gdk.ModifierType.SHIFT_MASK:
            dx, dy = dy, 0
        if abs(dx) > abs(dy):
            moved = window.table_scroll(*pointer, -48*dx)
            if moved:
                area.queue_draw()
                if window.tracks_bars:
                    start_motion()
            return moved
        if not dy:
            return False
        code, arg = painter.scroll_event(window, *pointer, dy, pointer_page())
        if code == 87:
            area.queue_draw()
            return True
        if code in (63, 64):
            return action(code)
        if code == 75:
            return dispatch(code, arg)
        return dispatch(code, arg, *pointer)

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
            result = "changed" if busy or ime.mark or window is not target else target.paste(frame, text)
            if result == "changed":
                notify("The editor changed. Paste again at the current selection.")
            elif result == "limit":
                notify("This text will not fit. Paste a shorter selection.")
            elif result == "inserted":
                if autosave and not page:
                    autosave.changed()
                area.queue_draw()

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

    def key_release(ctl, keyval, *_):
        op, _, _, treatment = keyboard_signal(route_key, keyval, busy=busy, captured=bool(captured))
        return op == 1 or (bool(treatment) and ime.filter(ctl.get_current_event()))

    def key(event, keyval, code, flags, *, replay=False):
        mod = Gdk.ModifierType
        control = 2 if flags & (mod.ALT_MASK | mod.SUPER_MASK) else int(bool(flags & mod.CONTROL_MASK))
        char = chr(Gdk.keyval_to_unicode(keyval))
        kind = 0
        if page:
            kind = next((index for cls, index in (
                (RewindPage, 10), (SearchPage, 2), (QueuePage, 3), (ProjectPage, 4), (Picker, 5)
            ) if isinstance(page, cls)), None)
            if kind is None:
                kind = {"harness-settings": 6, "reports": 7, "limits": 8, "usage": 9}.get(window.tree[0].key, 1)
        op, arg, mods, treatment = route_key(
            keyval, Gdk.keyval_to_lower(keyval), bool(flags & mod.SHIFT_MASK), control, kind,
            window.active, busy, saving_edit is not None, bool(outbox), bool(captured),
            bool(held_edit), editable, bool(reviews), char.isprintable(), len(pending),
            phase=3 if replay else 0, targets=bool(editable_tasks() or actionable_images() or window.tracks_links),
            focused=bool(window.task_focus or window.link_focus or window.picture_focus),
            help_visible=window.picture_help is not None, marked=bool(ime.mark))
        if op == 21:
            hover(None)
            return True
        if op == 20:
            if task_action(DOCUMENT_ACTIONS[arg]) or mods:
                return True
            op = 0
        if treatment and ime.context and ime.filter(event, treatment=treatment, cancel_miss=not event.is_modifier()):
            return True
        if op == 2:
            return action(arg)
        if op == 3:
            return dispatch(arg, mods)
        if op == 4:
            return editor_action(arg, mods)
        if op in (5, 6, 7):
            return dispatch(arg, mods, 0, 0, {5: char, 6: "z", 7: "a"}[op])
        if op in (8, 9):
            if copy_text(window.selection(cut=op == 9)) and op == 9:
                return dispatch(6)
        elif op == 10:
            return paste_text()
        elif op == 11:
            area.get_root().close()
        elif op == 12:
            reviews.open()
        elif op == 13:
            cancel()
        elif op == 14:
            return delivery("submit", window.active)
        elif op == 15:
            command = schedule.escape(current_editor(window, window.active).thread)
            return delivery(command, window.active) if command else False
        elif op == 16:
            pending.append((event, keyval, code, flags))
        elif op == 17:
            notify("Wait for the queue to update before trying again.")
        elif op == 18:
            notify("Wait for this change to finish, then press Enter again.")
        elif op == 19:
            notify("Input paused while the workspace is busy.")
        return op != 0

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

    with keyboard_router() as route_key, ThreadPoolExecutor(max_workers=1) as worker:
        ime = InputMethod(area, Gtk.IMMulticontext, GLib.idle_add, composed, notify,
                          router=route_key, available=lambda: not busy)
        if create is not None:
            display = None
            page = ProjectForm(scene, None).page()
            window = page.window
        else:
            display = Display(scene, recovery=recovery) if initial is None else open_draft(scene, recovery, initial)
            window = display.window
            try:
                install_markdown(window)
            except (OSError, TypeError, ValueError, subprocess.SubprocessError):
                display.close()
                raise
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
        motion.connect("leave", leave_links)
        area.add_controller(motion)
        wheel = Gtk.EventControllerScroll.new(Gtk.EventControllerScrollFlags.BOTH_AXES |
                                              Gtk.EventControllerScrollFlags.DISCRETE)
        wheel.connect("scroll", scroll)
        area.add_controller(wheel)
        keyboard = Gtk.EventControllerKey()
        keyboard.connect("key-pressed", lambda ctl, *args: key(ctl.get_current_event(), *args))
        keyboard.connect("key-released", key_release)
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


Launch = namedtuple("Launch", "scene route private slot review enabled readings codex report facts")


def launch(argv, program=HERE / "build/launch"):
    """Decode the validated launch plan without opening any workspace or provider."""
    try:
        result = subprocess.run([program, *argv], capture_output=True, timeout=5)
    except subprocess.TimeoutExpired:
        raise ValueError("Desktop argument validation timed out.") from None
    if result.returncode or result.stderr:
        reason = result.stderr.decode(errors="replace").strip() or "Invalid desktop arguments."
        raise ValueError(f"{reason}\nusage: window.py [SCENE] [OPTIONS] (see --help)")
    data = result.stdout
    if data.startswith(b"usage: "):
        sys.stdout.buffer.write(data)
        raise SystemExit(0)
    if len(data) < 14 or data[0] or data[-1]:
        raise ValueError("Invalid desktop launch plan.")
    route, slot, review, nt, np, nr, nf = data[1:8]
    fields = data[8:-1].split(b"\0")
    if len(fields) != 6+nt+np+5*nr+nf or route not in (0, 1, 3, 6, 11, 14):
        raise ValueError("Incomplete desktop launch plan.")
    values = map(os.fsdecode, fields)
    sample, directory, private, snapshot, codex, report = (next(values) for _ in range(6))
    threads = tuple(int(next(values)) for _ in range(nt))
    enabled = dict(next(values).split("=", 1) for _ in range(np))
    reports = tuple(tuple(next(values) for _ in range(5)) for _ in range(nr))
    scene = Workspace(Path(directory).absolute(), threads, bool(route & 2)) if route else sample
    readings = limits.Reports(reports) if reports else Path(snapshot) if snapshot else None
    return Launch(scene, route, private, slot, bool(review), {k: Path(v) for k, v in enabled.items()},
                  readings, codex, report or None, list(values) or None)


def main(argv):
    if not all((HERE / "build" / name).is_file() for name in ("desktop", "keyboard", "launch")):
        raise ValueError("Build the desktop with kern/desktop/check first.")
    plan = launch(argv)
    if plan.enabled and not (HERE / "build/outbox").is_file():
        raise ValueError("Build the delivery display with kern/desktop/check first.")
    if plan.route and not (HERE / "build/store").is_file():
        raise ValueError("Build the store with kern/desktop/check first.")
    if plan.route & 1:
        check_format(plan.scene)
    initial = prompt(plan.scene, plan.facts, plan.report) if plan.facts or plan.report else None
    readings = plan.readings
    with ExitStack() as leases:
        if plan.codex:
            readings = leases.enter_context(closing(limits.Live(Path(plan.codex))))

        def open_session():
            if plan.route & 8:
                recovery = Recovery(plan.scene, Path(plan.private), plan.slot, opening=bool(plan.route & 1))
                return leases.enter_context(closing(recovery))
            return None

        create = open_session if plan.route & 4 else None
        session = None if create else open_session()
        return run(plan.scene, session, initial, limits_snapshot=readings, executables=plan.enabled,
                   create=create, grok_review=plan.review)


if __name__ == "__main__":
    try:
        raise SystemExit(main(sys.argv[1:]))
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        print(f"P3 Code: {error}", file=sys.stderr)
        raise SystemExit(2)
