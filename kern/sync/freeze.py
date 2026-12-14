"""Link only the isolated Rust draft probes with the current local product."""
import json
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
work = Path(sys.argv[1]).resolve()
records = subprocess.check_output(["cargo", "build", "--locked", "--offline", "--lib",
                                   "--message-format=json-render-diagnostics"], cwd=ROOT)
libs = {}
for row in map(json.loads, records.splitlines()):
    if row["reason"] == "compiler-artifact":
        for path in row["filenames"]:
            if path.endswith(".rlib"):
                libs[row["target"]["name"]] = Path(path)
exe = work / "oracle"
args = ["bin/rustc-slot", "rustc", "--edition=2024", "-Funsafe_code", "-Dwarnings",
        "-L", "dependency=" + str(libs["omarchycode"].parent / "deps")]
for name in ("omarchycode", "anyhow", "blake3", "tempfile", "rusqlite", "serde_json"):
    args += ["--extern", f"{name}={libs[name]}"]
subprocess.run([*args, HERE / "reference.rs", "-o", exe], check=True, cwd=ROOT)
home = work / "home"
home.mkdir()
subprocess.run([exe, work / "rust"], cwd=work, check=True, timeout=60,
               env={"TMPDIR": str(work), "HOME": str(home), "XDG_STATE_HOME": str(home)})
