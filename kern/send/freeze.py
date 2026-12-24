"""Compile the private Rust queue methods with synthetic clocks and inert endpoints."""
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
WORK = Path(sys.argv[1])
template = (ROOT / "examples/kern_core_reference/send.rs").read_text()


def splice(tag, path, begin, end):
    global template
    text = (ROOT / path).read_text()
    assert text.count(begin) == 1, (path, begin)
    start = text.index(begin)
    body = text[start:text.index(end, start)]
    if tag == "pane":
        assert body.count("store: &omarchycode::Store") == 1
        body = body.replace("store: &omarchycode::Store", "store: &Store")
    if tag in ("outbox", "submit"):
        body += "\n}"
    marker = "// @" + tag + "@"
    assert template.count(marker) == 1
    template = template.replace(marker, body)


recovery = (ROOT / "examples/kern_core_reference/send_recovery.rs").read_text()
template = template.replace("    // @queue@", "    // @queue@\n" + recovery)
template = template.replace('trace.finish(root, "desktop")', 'recovery::freeze(root)?; trace.finish(root, "desktop")')
splice("snapshot", "desktop/src/session.rs", "    fn snapshot(app:", "    fn restore(self,")
desktop = "desktop/src/outbox.rs"
edit = "desktop/src/outbox/edit.rs"
hold = "desktop/src/unsend.rs"
terminal = "src/tui/outbox.rs"
splice("queue", desktop, "const LIMIT:", "impl Submission")
splice("ops", desktop, "impl Queue {", "impl Pane {")
splice("enqueue", desktop, "    pub fn can_queue(", "    fn save_queue(")
splice("advance", desktop, "    fn queue_slot(", "    pub fn queue_strip(")
splice("restore", hold, "    pub fn restore_held(", "    pub fn send_strip(")
splice("hold", hold, "pub use omarchycode::SEND_GRACE", "pub enum Stage")
splice("dispatch", hold, "impl Job {", "impl Studio {")
splice("edit", edit, "const STALE:", "fn revised(")
splice("revise", edit, "fn revised(", "impl Studio {")
splice("prepare", edit, "    fn prepare_queue_edit(", "    pub fn save_queued_edit(")
splice("replace", edit, "    fn replace_queued_text(", "    pub fn queued_editor(")
splice("outbox", terminal, "const LIMIT:", "    pub fn preview(")
splice("pane", terminal, "impl Pane {", "impl Desk {")
splice("escape", "src/tui/hold.rs", "    pub(super) fn escape_turn(", "\n}")
splice("submit", "src/tui/hold.rs", "impl Desk {\n    pub(super) fn submit_draft(", "\n}\n")
splice("terminal_hold", "src/tui/hold.rs", "pub(super) struct Hold", "impl Desk {")
assert "// @" not in template
source = WORK / "fixture.rs"
source.write_text(template)
# Cargo identifies the exact rlibs, even when several profiles share the target.
built = subprocess.run(["cargo", "build", "--locked", "--offline", "--lib", "--message-format=json"],
                       cwd=ROOT, check=True, stdout=subprocess.PIPE)
libs = {}
for line in built.stdout.splitlines():
    artifact = json.loads(line)
    if artifact["reason"] == "compiler-artifact":
        for name in artifact["filenames"]:
            if name.endswith(".rlib"):
                libs[artifact["target"]["name"]] = Path(name)
exe = WORK / "freeze"
compiler = "clippy-driver" if sys.argv[2:] == ["--lint"] else "rustc"
args = ["bin/rustc-slot", compiler, "--edition=2024", "-Funsafe_code", "-Dwarnings", source, "-o", exe,
        "-L", "dependency=" + str(libs["omarchycode"].parent / "deps")]
for name in ("omarchycode", "anyhow", "serde", "serde_json", "tempfile"):
    args.extend(["--extern", f"{name}={libs[name]}"])
subprocess.run(args, cwd=ROOT, check=True)
subprocess.run([exe, WORK / "reference"], check=True)

oracle = WORK / "targets"
args = ["bin/rustc-slot", compiler, "--edition=2024", "-Funsafe_code", "-Dwarnings",
        ROOT / "kern/send/targets.rs", "-o", oracle,
        "-L", "dependency=" + str(libs["omarchycode"].parent / "deps")]
for name in ("omarchycode", "anyhow", "blake3", "rusqlite", "tempfile"):
    args.extend(["--extern", f"{name}={libs[name]}"])
subprocess.run(args, cwd=ROOT, check=True)
with (WORK / "reference/digests.out").open("wb") as out:
    subprocess.run([oracle], check=True, stdout=out)
