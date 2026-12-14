"""Build the terminal and its private session, controller and watcher tools."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent


def section(source, first, last):
    if source.count(first) != 1 or source.count(last) != 1:
        raise ValueError(f"Review the native source boundary {first!r} to {last!r}")
    start = source.index(first)
    return source[start:source.index(last, start)]


def program():
    store = (HERE.parent / "store/store.kn").read_text()
    core = (HERE.parent / "core/core.kn").read_text()
    # The CLI retains its shared lock until exit. Return the descriptor
    # here so a live view can release it immediately after loading.
    lock = section(store, "  proc read_lock()", "  # Append the transaction payload")
    for fd in ("ro", "fd"):
        line = f'try lock({fd},1) else {{ fail("store: cannot lock the store"); }}'
        assert lock.count(line) == 1
        lock = lock.replace(line, line + f"\n    view_fd={fd};")
    read = section(store, "  proc read_up_to(", "  # Read under one exclusive lock")
    for field in ("start", "valid", "size"):
        assignment = f"    log_{field}={field};\n"
        assert read.count(assignment) == 1
        read = read.replace(assignment, "")
    main = (HERE / "terminal.kn").read_text()
    # Use Rune's forward scanner without the desktop Backspace and
    # scalar-caret query procedures. Kern rejects unused procedures.
    scan = (Path(os.environ["KERN_TREE"]) / "rune/grapheme/scan.kn").read_text()
    components = {
        "scanner": section(scan, "  proc gb_entry(", "  proc gb_delete("),
        "width": (HERE / "reference/width.kn").read_text(),
        "readers": (
            read
            + lock
            + section(store, "  proc keyed_table(", "  proc projects_table()")
            + section(store, "  proc messages_table()", "  # Compaction only replaces")
            + section(store, "  proc ieq(", "  proc threads_cmd()")
            + section(store, "  proc number_arg(", "  # ---- Explicit project saves.")
            + section(core, "  proc lower(c)", "  # Write code point c as UTF-8.")
        ),
    }
    for part in ("clusters", "private", "live", "view", "delivery", "queue", "text", "editor", "history", "review", "screen", "keys"):
        components[part] = (HERE / f"{part}.kn").read_text()
    for name, body in components.items():
        marker = "# @" + name + "@"
        assert main.count(marker) == 1
        main = main.replace(marker, body)
    return main


if __name__ == "__main__":
    target = Path(sys.argv[1]) if len(sys.argv) == 2 else HERE / ".build/terminal"
    target.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as folder:
        task = Path(folder) / "viewer.kn"
        task.write_text(program())
        subprocess.run([HERE.parent / "watch/build.sh", target.parent.absolute()], check=True)
        subprocess.run([sys.executable, "-B", HERE.parent / "send/build.py", target.with_name("durable")], check=True)
        for source, binary in ((HERE.parent / "recovery/session.kn", target.with_name("session")),
                               (task, target)):
            subprocess.run([os.environ["KERN"], "--json", "build", source, "--include", os.environ["KERN_TREE"],
                            "--io", "--files", "-o", binary], check=True)
