"""Build the Rust geometry and transcript methods outside the product."""
from pathlib import Path
import json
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
        "next": section("tui.rs", "    fn next_pane(", "    fn handle("),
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
    for name in ("anyhow", "omarchycode", "serde", "crossterm", "unicode_width", "unicode_segmentation", "rusqlite"):
        args += ["--extern", f"{name}={libs[name]}"]
    subprocess.run([*args, fixture, "-o", exe], check=True, cwd=ROOT)
    return exe


if __name__ == "__main__":
    output = WORK / "reference"
    output.mkdir()
    subprocess.run([build(), output], stdin=subprocess.DEVNULL, check=True, cwd=WORK, timeout=30)
