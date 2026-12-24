"""Check the exact test oracle against the desktop Rust helpers on fresh reports."""
import os
from pathlib import Path
import subprocess
import sys

sys.path.insert(0, os.environ["KERN_TREE"])
from page_test import share_label

ROOT = Path(__file__).resolve().parents[2]
WORK = Path(sys.argv[1])
UI = ROOT / "desktop/src/statistics.rs"
VIEW = UI.with_suffix("") / "view.rs"


def function(path, signature):
    source = path.read_text()
    assert source.count(signature) == 1
    start = source.index(signature)
    return source[start:source.index("\n}", start) + 2]


def value(amount, cost):
    if cost:
        return f"{amount // 1000000}.{amount % 1000000:06d}f64"
    return f"float({amount})"


# Take the full Statistics totals, even for ranks below the first 16.
# Rust's tagged output has zero for a sum of entirely missing token rows.
# Check numeric formatting here. The page tests check the null projection.
pairs = {}
for case in ("day", "week", "month", "quarter", "limits", "fall"):
    lines = (WORK / "reference" / f"{case}.out").read_text().splitlines()
    total = lines[1].split()[-3:-1]
    for line in lines:
        if not line.startswith("provider "):
            continue
        for cost, (part, whole) in enumerate(zip(line.split()[-2:], total, strict=True)):
            if "~" not in (part, whole):
                pairs[int(part), int(whole), cost] = None
for n in (0, 1, 2, 1998, 1999, 2000):
    pairs[n, 2000, 0] = None
for n in (1, 3, 5, 7):
    pairs[n, 16, 0] = None
pairs[0, 0, 1] = None

data = ",\n".join(f"({value(a, c)}, {value(b, c)})" for a, b, c in pairs)
driver = """
use std::io::{self, Write};

fn main() -> io::Result<()> {
    let mut out = io::stdout().lock();
    for (part, whole) in [VECTORS] {
        let label = share(part, whole).map_or_else(String::new, percent);
        writeln!(out, "{label}")?;
    }
    Ok(())
}
"""
program = "\n".join([function(VIEW, "fn share("), function(VIEW, "fn float("),
                     function(UI, "pub fn percent("), driver.replace("VECTORS", data)])
binary = WORK / "shares"
subprocess.run([ROOT / "bin/rustc-slot", "rustc", "--edition=2024", "-Funsafe_code",
                "-Dwarnings", "-o", binary, "-"], input=program.encode(), check=True, cwd=WORK)
rust = subprocess.check_output([binary], env={}, cwd=WORK, timeout=5).decode().splitlines()
for (part, whole, cost), actual in zip(pairs, rust, strict=True):
    assert actual == share_label(part, whole), (part, whole, cost, actual)
print(f"ok   statistics ({len(pairs)} numeric share labels from the Rust desktop helpers)")
