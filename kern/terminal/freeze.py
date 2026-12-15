"""Build the Rust geometry and transcript methods outside the product."""
from pathlib import Path
import json
from statistics import median
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
WORK = Path(sys.argv[1]).absolute()


def section(path, begin, end):
    source = (ROOT / "src" / path).read_text()
    assert source.count(begin) == 1
    start = source.index(begin)
    return source[start:source.index(end, start)]


def build():
    source = (HERE / "reference.rs").read_text()
    prefix = section("tui.rs", "self.reply = format!", ";\n")
    expected = prefix.replace("self.reply =", "let mut reply =").replace(
        r'\n{}   ", self.provider', r'\n{provider}   "')
    assert source.count(expected) == 1, "Review the Rust reply prefix"
    for name, body in {
        "store": section("../examples/store_reference.rs", "const THREADS:", "// A parent, three handoff"),
        "geometry": section("tui/grid.rs", "impl Desk {\n    pub(super) fn geometry", "\nimpl Desk {\n    pub fn restore"),
        "resize": section("tui/grid.rs", "    pub fn resize(", "\n}\n\nimpl Desk"),
        "reuse": section("tui/picker.rs", "            Action::Prompt(i) => {",
                         "            Action::Message(i) => {").split("{", 1)[1].rsplit("}", 1)[0],
        "next": section("tui.rs", "    fn next_pane(", "    fn handle("),
        "outbox": section("tui/outbox.rs", "const LIMIT:", "impl Pane {"),
        "withdraw": section("tui/outbox.rs", "    fn withdraw(", "    fn toggle("),
        "take": section("tui/outbox.rs", "    pub(super) fn take_draft(", "    fn enqueue("),
        "typing": section("tui.rs", "            KeyCode::Backspace => {", "            KeyCode::Enter if"),
        "paste": section("tui.rs", "        let text = self.store.name_thread_links(text);", "    /// Writes what Copy").split("        Ok(())")[0],
        "clear": section("tui/outbox.rs", "fn clear_draft(", "        let files = std::mem::take").split("{", 1)[1],
        "draft": section("tui.rs", "fn draft_rows(", "fn rgb(") + section("tui.rs", "fn wrap(", "#[cfg(test)]"),
        "clip": section("tui.rs", "fn clip(", "fn wrap("),
        "transcript": (ROOT / "src/tui/transcript.rs").read_text().split("#[cfg(test)]")[0],
    }.items():
        marker = "// @" + name + "@"
        assert source.count(marker) == 1
        source = source.replace(marker, body)
    fixture = WORK / "oracle.rs"
    fixture.write_text(source)
    cargo = subprocess.run(["cargo", "build", "--locked", "--offline", "--lib", "--message-format=json"],
                           cwd=ROOT, stdout=subprocess.PIPE, check=True)
    libs = {}
    for row in cargo.stdout.splitlines():
        obj = json.loads(row)
        if obj["reason"] == "compiler-artifact":
            for path in obj["filenames"]:
                if path.endswith(".rlib"):
                    libs[obj["target"]["name"]] = Path(path)
    exe = WORK / "oracle"
    args = ["bin/rustc-slot", "rustc", "--edition=2024", "-Funsafe_code", "-Dwarnings",
            "-Adead_code", "-L", "dependency=" + str(libs["omarchycode"].parent / "deps")]
    for name in ("anyhow", "omarchycode", "serde", "serde_json", "crossterm", "unicode_width", "unicode_segmentation", "rusqlite"):
        args += ["--extern", f"{name}={libs[name]}"]
    subprocess.run([*args, fixture, "-o", exe], check=True, cwd=ROOT)
    return exe


if __name__ == "__main__":
    output = WORK / "reference"
    output.mkdir()
    binary = build()
    subprocess.run([binary, output], stdin=subprocess.DEVNULL, check=True, cwd=WORK, timeout=30)
    if sys.argv[2:] == ["--measure-forks"]:
        subprocess.run([binary, WORK, "--measure-forks"], stdin=subprocess.DEVNULL,
                       check=True, cwd=WORK, timeout=30)
        samples = [int(line) for line in (WORK / "fork-times").read_text().splitlines()]
        assert len(samples) == 10
        print(f"regenerate six rows, Rust store median {median(samples)/1e6:.3f} ms")
    if sys.argv[2:] == ["--measure-messages"]:
        subprocess.run([binary, WORK, "--measure-messages"], stdin=subprocess.DEVNULL,
                       check=True, cwd=WORK, timeout=30)
        samples = [list(map(int, line.split())) for line in (WORK / "message-times").read_text().splitlines()]
        assert len(samples) == 20
        print("523 messages, Rust store median ms to open, miss, edit",
              *(f"{median(part)/1e6:.3f}" for part in zip(*samples)))
    if sys.argv[2:] == ["--measure-catalog"]:
        subprocess.run([binary, WORK, "--measure-catalog"], stdin=subprocess.DEVNULL,
                       check=True, cwd=WORK, timeout=30)
        samples = [list(map(int, line.split())) for line in (WORK / "times").read_text().splitlines()]
        for count in (50, 5000):
            paired = [(a, b) for n, a, b in samples if n == count]
            assert len(paired) == 20
            print(count, "prompts, Rust store median ms for 20 unfiltered queries and misses",
                  *(f"{median(part)/1e6:.3f}" for part in zip(*paired)))
