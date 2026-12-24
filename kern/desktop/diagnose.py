"""Transport Omarchy crash facts into a fresh, unsent workspace editor."""
from contextlib import ExitStack, closing
import os
from selectors import DefaultSelector, EVENT_READ
import struct
import subprocess
from time import monotonic

from host import Display, HERE, staged_change

CAPTURE = 1048576


def journal(verb, pid):
    """A missing, expired or unavailable journal must not block a draft."""
    try:
        with subprocess.Popen(["coredumpctl", verb, str(pid), "--no-pager", "--no-legend"],
                              stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                              stderr=subprocess.DEVNULL) as task, DefaultSelector() as ready:
            ready.register(task.stdout, EVENT_READ)
            end = monotonic() + 3
            data = bytearray()
            try:
                while len(data) <= CAPTURE and (left := end - monotonic()) > 0 and ready.select(left):
                    chunk = os.read(task.stdout.fileno(), min(65536, CAPTURE + 1 - len(data)))
                    if not chunk:
                        if task.wait(timeout=max(0, end - monotonic())) == 0:
                            return data.decode(errors="replace").replace("\0", "�")
                        break
                    data.extend(chunk)
            finally:
                if task.poll() is None:
                    task.kill()
    except (OSError, subprocess.TimeoutExpired):
        pass
    return ""


def query(scene, *args, data=b""):
    result = subprocess.run([HERE / "build/store", scene.directory, *map(str, args)],
                            input=data, capture_output=True, timeout=10)
    if result.returncode:
        raise ValueError(result.stderr.decode(errors="replace").strip() or "Could not read the crash report.")
    return result.stdout


def number(raw, maximum):
    if not raw.isascii() or not raw.isdecimal() or len(raw) > 20 or not 0 < int(raw) <= maximum:
        raise ValueError("Choose a positive process or report number.")
    return int(raw)


def prompt(scene, facts=None, report=None):
    if not scene.editable or (facts is None) == (report is None):
        raise ValueError("Choose one crash in a writable workspace.")
    if report is not None:
        raw, _, signal = query(scene, "crash-report", number(report, 2**63 - 1)).partition(b"\n")
        facts = (raw.decode("ascii"), None, None, signal.decode() or None)
    if not 1 <= len(facts) <= 4:
        raise ValueError("Use --diagnose PID [PROCESS BINARY SIGNAL].")
    pid = number(facts[0], 2**32 - 1)
    supplied = tuple(facts[1:]) + (None,) * (4 - len(facts))
    mask = sum(1 << i for i, value in enumerate(supplied) if value is not None)
    root = os.environ.get("OMARCHY_PATH", "/usr/share/omarchy")
    fields = (root, *supplied, journal("info", pid), journal("list", pid))
    body = bytearray()
    for value in fields:
        data = (value or "").encode()
        body.extend(struct.pack("<I", len(data)))
        body.extend(data)
    return query(scene, "diagnose", pid, mask, data=body).decode()


def reports_page(scene):
    if not scene.editable:
        raise ValueError("Open a writable workspace to diagnose a report.")
    table = query(scene, "reports")
    if not table.startswith(b"table reports {") or len(table) > 786432:
        raise ValueError("Could not load local reports.")
    return Display(scene, page=(HERE / "catalog.kn").read_bytes() + table)


def dismiss_report(scene, target):
    """Close exactly the reviewed occurrence count, then load a new list."""
    if (not scene.editable or len(target) != 2 or any(type(x) is not int for x in target)
            or not 0 < target[0] < 2**63 or not 0 < target[1] < 2**31):
        raise ValueError("Choose a local report.")
    ident, count = target
    raw = query(scene, "dismiss-incident", ident, count)
    if raw != f"id occurrences\n{ident} {count}\n".encode():
        raise ValueError("Could not confirm dismissal. Reload Reports.")
    try:
        return reports_page(scene)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        raise ValueError("Report dismissed locally. Reload Reports to refresh the list.") from error


def diagnose_report(scene, window, target):
    if not scene.editable or len(target) != 5 or any(type(x) is not int for x in target):
        raise ValueError("Choose a local report.")
    raw = query(scene, "report-target", *target)
    pid, sep, detail = raw.partition(b"\n")
    if not sep or pid != str(target[3]).encode():
        raise ValueError("Invalid report target.")
    if pid == b"0":
        text = detail.decode()
    else:
        text = prompt(scene, (pid.decode(), None, None, detail.decode() or None))
        if query(scene, "report-target", *target) != raw:
            raise ValueError("Report changed. Reload the reports and try again.")
    return insert_draft(scene, window, text)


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
