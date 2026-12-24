"""Transport the native usage snapshot or open its detached renderer."""
import time

from host import Display, HERE, NativePage, Workspace, page_bytes


def command(scene, periods, tab, now, zone):
    if not isinstance(scene, Workspace) or not scene.editable or type(periods) is not int:
        raise ValueError("Invalid usage request.")
    cmd = [HERE / "build/statistics", scene.directory, "usage-view", str(periods), str(tab),
           str(int(time.time()) if now is None else now)]
    if zone is not None:
        cmd.append(zone)
    return cmd


def snapshot(scene, periods, *, now=None, zone=None):
    data = page_bytes(command(scene, periods, "snapshot", now, zone), "Cannot load usage.")
    if not data.startswith(b"table usage {\n") or len(data) > 917504:
        raise ValueError("Invalid or oversized usage report.")
    return data


def usage_page(scene, periods, tab, *, now=None, zone=None):
    if type(tab) is not int:
        raise ValueError("Invalid usage tab.")
    cmd = command(scene, periods, tab, now, zone)
    return Display(scene, page=NativePage(cmd, "Cannot load usage.", b"table usage_view {\n"))
