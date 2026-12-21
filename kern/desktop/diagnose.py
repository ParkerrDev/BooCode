"""Transport Omarchy crash facts into a fresh, unsent workspace editor."""
from contextlib import ExitStack, closing
import subprocess

from host import Display, HERE, NativePage, staged_change

STORE = HERE / "build/store"


def command(scene, mode, *args):
    if not scene.editable:
        raise ValueError("Choose a writable workspace.")
    return [HERE / "build/diagnose", STORE, scene.directory, mode, *map(str, args)]


def request(scene, mode, *args):
    result = subprocess.run(command(scene, mode, *args), stdin=subprocess.DEVNULL,
                            capture_output=True, timeout=40)
    if result.returncode or not result.stdout:
        raise ValueError(result.stderr.decode(errors="replace").strip() or "Could not read the crash report.")
    return result.stdout.decode()


def prompt(scene, facts=None, report=None):
    if not scene.editable or (facts is None) == (report is None):
        raise ValueError("Choose one crash in a writable workspace.")
    if report is not None:
        return request(scene, "report", report)
    return request(scene, "facts", *facts)


def reports_page(scene):
    page = NativePage(command(scene, "reports"), "Could not load local reports.", b"table reports {")
    return Display(scene, page=page)


def dismiss_report(scene, target):
    """Close exactly the reviewed occurrence count, then load a new list."""
    if len(target) != 2 or any(type(x) is not int for x in target):
        raise ValueError("Choose a local report.")
    request(scene, "dismiss", *target)
    try:
        return reports_page(scene)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        raise ValueError("Report dismissed locally. Reload Reports to refresh the list.") from error


def diagnose_report(scene, window, target):
    if not scene.editable or len(target) != 5 or any(type(x) is not int for x in target):
        raise ValueError("Choose a local report.")
    return insert_draft(scene, window, request(scene, "target", *target))


def open_draft(scene, recovery, text):
    with closing(Display(scene, recovery=recovery)) as previous:
        return insert_draft(scene, previous.window, text)


def insert_draft(scene, window, text):
    """Accept a new pane only after its preview holds the entire prompt."""
    data = text.encode()
    if not scene.editable or not 0 < len(data) <= 131072 or b"\0" in data:
        raise ValueError("Cannot open this draft in the workspace.")
    with ExitStack() as cleanup:
        name, args = window.action(1)
        if name == "full":
            name, args = window.action(4)
        if name != "change":
            raise ValueError("Make room in the workspace before opening a new draft.")
        with staged_change(scene, args) as preview:
            display = Display(scene, window.handover(), page=preview)
            cleanup.callback(display.close)
            target = display.window
            if target.record()[1] or target.action(16, len(data))[0] != "fits":
                raise ValueError("The new draft will not fit. Existing text is unchanged.")
            target.send(31, target.active, len(data), len(data), text)
            if target.record()[1] != data:
                raise ValueError("The new draft did not load completely.")
        cleanup.pop_all()
        return display
