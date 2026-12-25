"""Regenerate path_escape.kn with the reference toolchain, outside the app build."""
from pathlib import Path
import subprocess
import tempfile

REFERENCE = r"""
use std::io::{self, Write};
fn main() -> io::Result<()> {
    let mut output = io::BufWriter::new(io::stdout().lock());
    let mut state = false;
    for value in 160..=0x10ffff {
        if let Some(ch) = char::from_u32(value) {
            let escaped = format!("{:?}", ch.to_string()).starts_with("\"\\u{");
            if escaped != state {
                writeln!(output, "{value}")?;
                state = escaped;
            }
        }
    }
    Ok(())
}
"""


def table():
    with tempfile.TemporaryDirectory() as temp:
        program = Path(temp)/"classify"
        subprocess.run(["rustc", "--edition", "2024", "-O", "-o", program, "-"],
                       input=REFERENCE.encode(), check=True)
        points = subprocess.check_output([program], text=True).splitlines()
    version = subprocess.check_output(["rustc", "--version"], text=True).strip()
    yield "# Path debug escape transitions from path_table.py using " + version
    for start in range(0, len(points), 256):
        yield f"list ap_points{start//256} {{"
        for offset in range(start, min(len(points), start+256), 16):
            yield "  " + " ".join(points[offset:min(start+256, offset+16)])
        yield "}"
    yield f"fn ap_transitions() = {len(points)}"


if __name__ == "__main__":
    print("\n".join(table()))
