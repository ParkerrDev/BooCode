"""Read a native usage snapshot into a detached desktop renderer."""
import subprocess
import time

from host import Display, HERE, Workspace


RANGES = {24: "day", 7: "week", 30: "month", 90: "quarter"}


def snapshot(scene, periods, *, now=None, zone=None):
    if not isinstance(scene, Workspace) or not scene.editable or periods not in RANGES:
        raise ValueError("Invalid usage request.")
    cmd = [HERE / "build/statistics", scene.directory, "usage-page", RANGES[periods],
           str(int(time.time()) if now is None else now)]
    if zone is not None:
        cmd.append(zone)
    result = subprocess.run(cmd, stdin=subprocess.DEVNULL, capture_output=True, timeout=15)
    if result.returncode:
        raise ValueError(result.stderr.decode(errors="replace").strip() or "Cannot load usage.")
    if not result.stdout.startswith(b"table usage {\n") or len(result.stdout) > 917504:
        raise ValueError("Invalid or oversized usage report.")
    return result.stdout


def usage_page(scene, periods, tab, *, now=None, zone=None):
    if tab not in range(4):
        raise ValueError("Invalid usage tab.")
    data = snapshot(scene, periods, now=now, zone=zone)
    view = f"table usage_view {{\ntab\n{tab}\n}}\n".encode()
    return Display(scene, page=(HERE / "catalog.kn").read_bytes() + view + data)
