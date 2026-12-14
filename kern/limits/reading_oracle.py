"""Compile the private Rust discovery and account projections without RPC or files."""
from pathlib import Path
import json
import subprocess

from report_oracle import HERE, ROOT, portion


def build(work):
    discovery = (ROOT / "src/provider/discovery/limits.rs").read_text()
    usage = (ROOT / "src/accounts/usage.rs").read_text()
    codex = (ROOT / "src/accounts/usage/codex.rs").read_text()
    projection = (HERE / "report_reference.rs").read_text()
    source = (portion(discovery, "fn stamp(", "impl Store {")
              + portion(usage, "fn field<'a>", "pub(super) fn summary(")
              + portion(codex, "fn plan(", "fn account(")
              + portion(projection, "fn seconds(", "fn main()"))
    (work / "reader.rs").write_text(source)
    unit = work / "oracle.rs"
    unit.write_bytes((HERE / "reading_reference.rs").read_bytes())
    records = subprocess.check_output(
        ["cargo", "build", "--locked", "--offline", "--lib", "--message-format=json-render-diagnostics"],
        cwd=ROOT, timeout=1200)
    libs = {}
    for item in map(json.loads, records.splitlines()):
        if item["reason"] == "compiler-artifact":
            for path in item["filenames"]:
                if path.endswith(".rlib"):
                    libs[item["target"]["name"]] = Path(path)
    exe = work / "oracle"
    args = ["bin/rustc-slot", "rustc", "--edition=2024", "-Funsafe_code", "-Dwarnings", unit,
            "-o", exe, "-L", f"dependency={libs['omarchycode'].parent / 'deps'}"]
    for name in ("omarchycode", "anyhow", "serde_json", "time"):
        args.extend(["--extern", f"{name}={libs[name]}"])
    subprocess.run(args, cwd=ROOT, check=True, timeout=120)
    return exe
