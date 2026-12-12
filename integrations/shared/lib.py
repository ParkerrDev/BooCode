"""Adds shared-workspaces' blocks to hyprland.lua, or takes them out.

  python3 lib.py add HYPRLAND_LUA
  python3 lib.py remove HYPRLAND_LUA

Three blocks, each between a ">>> shared-workspaces" and a "<<<" line: one
before Omarchy's bootstrap, one right after it (so the module stands in for
Omarchy's per-monitor allocator before the defaults load), and one at the end
(the keys, after every other binding). Adding them also takes out the one
line an older setup used, require("hypr.shared_workspaces").
"""
import os
import tempfile
import shutil
import sys
import time
from pathlib import Path

MARK = "-- >>> shared-workspaces"
END = "-- <<< shared-workspaces\n"
NOTE = " (install.sh adds this block, uninstall.sh removes it)\n"

BEFORE = (MARK + ": before Omarchy's bootstrap" + NOTE
          + "-- Omarchy's per-monitor allocator, kept long enough for shared-workspaces to\n"
          + "-- switch off the handlers it registered in this Hyprland.\n"
          + 'if type(package.loaded["default.hypr.monitor-workspaces"]) == "table" then\n'
          + '  _G.omarchy_previous_monitor_workspaces = package.loaded["default.hypr.monitor-workspaces"]\n'
          + "end\n" + END)
AFTER = (MARK + ": one set of workspaces for every display" + NOTE
         + 'if package.searchpath("hypr.shared-workspaces", package.path) then require("hypr.shared-workspaces") end\n'
         + END)
KEYS = (MARK + ": its keys" + NOTE
        + 'if package.searchpath("hypr.shared-workspaces-keys", package.path) then require("hypr.shared-workspaces-keys") end\n'
        + END)


def strip(lines):
    out, inside = [], False
    for line in lines:
        if line.startswith(MARK):
            inside = True
            continue
        if inside:
            if line == END or line.rstrip("\n") == END.rstrip("\n"):
                inside = False
            continue
        out.append(line)
    if inside:
        raise SystemExit("shared-workspaces: missing end marker. The config was left untouched")
    return out


def add(lines):
    lines = [l for l in strip(lines) if l.strip() != 'require("hypr.shared_workspaces")']
    at = [i for i, l in enumerate(lines) if l.startswith("dofile(") and "/default/hypr/bootstrap.lua" in l]
    if len(at) != 1:
        raise SystemExit("shared-workspaces: cannot find the one line that runs Omarchy's bootstrap.lua")
    i = at[0]
    lines[i + 1:i + 1] = [AFTER]
    lines[i:i] = [BEFORE]
    if lines and not lines[-1].endswith("\n"):
        lines[-1] += "\n"
    lines.append(KEYS)
    return lines


def main():
    action, path = sys.argv[1], Path(sys.argv[2]).resolve(strict=True)
    text = path.read_text()
    lines = text.splitlines(keepends=True)
    new = add(lines) if action == "add" else strip(lines)
    result = "".join(new)
    if result != text:
        shutil.copy2(path, f"{path}.bak.{time.time_ns()}")
        with tempfile.NamedTemporaryFile(mode="w", dir=path.parent, delete=False) as f:
            temporary = Path(f.name)
            try:
                f.write(result)
                f.flush()
                os.fsync(f.fileno())
                shutil.copymode(path, temporary)
                temporary.replace(path)
            finally:
                temporary.unlink(missing_ok=True)


main()
