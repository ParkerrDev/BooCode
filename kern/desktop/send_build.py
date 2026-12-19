"""Build the native desktop send worker with P3's existing pipe transport."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent


def section(source, start, end):
    first = source.index("  proc " + start + "(")
    return source[first:source.index("  proc " + end + "(", first)]


def source():
    terminal = HERE.parent/"terminal"
    relay = (terminal/"relay.kn").read_text()
    viewer = (terminal/"viewer.kn").read_text()
    controller = (HERE.parent/"send/controller.kn").read_text()
    whitespace = section(controller, "width", "classify").split("  # 0 invalid")[0]
    parts = [section(viewer, "end_arg", "directory_name"),
             section(viewer, "status", "stop"),
             section(viewer, "stop", "main").split('  include "stream.kn"')[0],
             section(relay, "milliseconds", "relay_ready"),
             section(relay, "transfer", "rows").replace('"terminal"', '"desktop"'),
             section(relay, "delay", "signal_watch"),
             section(relay, "tool_args", "add_profile"),
             section(relay, "store_reply", "alias_arguments"),
             section(relay, "digest", "envelope").split('  include "file_relay.kn"')[0],
             section(relay, "envelope", "dispatch"),
             whitespace.replace("body[", "prompt[").replace("width(", "file_width("),
             # Stages belong to display rows even when controller bindings differ.
             (terminal/"staging.kn").read_text().replace("pane*64", "slot*64")]
    transport = "".join(parts).replace('"bound"', '"bound-panel"')
    return ((HERE/"send_window.kn").read_text().replace("# PIPE_TRANSPORT", transport)
            .replace("# FILE_WORKER", (HERE/"file_worker.kn").read_text())
            .replace("# QUEUE_WORKER", (HERE/"queue_worker.kn").read_text()))


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        task = Path(tmp)/"send.kn"
        task.write_text(source())
        subprocess.run([os.environ["KERN"], "build", task, "--io", "--files", "--spawn",
                        "--include", os.environ["KERN_TREE"], "-o", sys.argv[1]], check=True)
