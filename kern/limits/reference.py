"""Compile the unchanged Rust desktop plus a private offscreen test in a temporary directory."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import tomllib

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]


def dependencies():
    manifest = tomllib.loads((ROOT / "desktop/Cargo.toml").read_text())
    names = {name.replace("-", "_") for spec in ("dependencies", "dev-dependencies")
             for name in manifest[spec]}
    command = ["cargo", "test", "--no-run", "--locked", "--offline", "-p", "omarchycode-desktop",
               "--message-format=json-render-diagnostics"]
    records = subprocess.check_output(command, cwd=ROOT, timeout=1200)
    for row in map(json.loads, records.splitlines()):
        if row["reason"] == "compiler-artifact" and row["target"]["name"] in names:
            for filename in row["filenames"]:
                if filename.endswith(".rlib"):
                    name = row["target"]["name"]
                    names.remove(name)
                    yield from ("--extern", f"{name}={filename}", "-L", f"dependency={Path(filename).parent}")
    if names:
        raise ValueError(f"missing dependencies {names}")


def capture(work):
    unit = work / "probe.rs"
    unit.write_text(f'include!("{ROOT}/desktop/src/main.rs");\n'
                    f'#[path="{HERE}/reference.rs"] mod limits_reference;\n')
    exe = work / "reference"
    version = tomllib.loads((ROOT / "desktop/Cargo.toml").read_text())["package"]["version"]
    env = dict(os.environ, CARGO_PKG_VERSION=version)
    subprocess.run(["rustc", "--test", "--edition=2024", *dependencies(), unit, "-o", exe],
                   env=env, check=True, timeout=180)
    output = work / "report"
    private = dict(HOME=str(work), XDG_CONFIG_HOME=str(work), TMPDIR=str(work),
                   LIMIT_REPORT=str(output), PATH="", RUST_TEST_THREADS="2")
    subprocess.run([exe, "--exact", "limits_reference::synthetic_limits",
                    "limits::tests::pools_average_what_is_left_and_price_a_reset_against_the_pool"],
                   env=private, cwd=work, check=True, timeout=30)
    return output.read_bytes()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as tmp:
        report = capture(Path(tmp))
        print(report.decode(), end="")
        assert report == (HERE / "reference/limits.out").read_bytes()
