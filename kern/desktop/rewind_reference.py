"""Rebuild the isolated Rust rewind fixture with the locked product library."""
import argparse
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]


def dependencies(records):
    flags = []
    for name in ("omarchycode", "rusqlite", "anyhow", "tempfile"):
        # The workspace fixture registers a scalar function. Cargo also
        # reports the build script's SQLite library without that feature.
        libs = [Path(path) for record in records if record["reason"] == "compiler-artifact"
                and record["target"]["name"] == name
                and (name != "rusqlite" or "functions" in record["features"])
                for path in record["filenames"] if path.endswith(".rlib")]
        if len(libs) != 1:
            raise ValueError(f"expected one runtime {name} library, got {len(libs)}")
        lib, = libs
        flags.extend(["--extern", f"{name}={lib}", "-L", f"dependency={lib.parent}"])
    return flags


def capture(folder):
    view = (ROOT/"desktop/src/view.rs").read_text()
    actions = (ROOT/"desktop/src/unsend.rs").read_text()
    assert "self.is_latest(pane, message.id)" in view and "Action::Rewind(thread, work.turn.clone())" in view
    assert "self.write(Change::Rewind(id, turn))" in actions
    assert "Rewound. The original is in history. File changes remain." in actions
    result = subprocess.run(["cargo", "build", "--locked", "--offline", "--lib", "-p", "omarchycode",
                             "--message-format=json-render-diagnostics"], cwd=ROOT, check=True, stdout=subprocess.PIPE)
    records = [json.loads(line) for line in result.stdout.splitlines()]
    flags = dependencies(records)
    probe = folder/"reference"
    subprocess.run(["rustc", "--edition=2024", *flags,
                    HERE/"rewind_reference.rs", "-o", probe], cwd=ROOT, check=True, timeout=90)
    # The only executable on the probe's PATH is the offline test child.
    (folder/"claude").symlink_to(HERE.parent/"provider/fixture.py")
    env = dict(HOME=str(folder), TMPDIR=str(folder), PATH=str(folder), LANG="C.UTF-8")
    return subprocess.check_output([probe], cwd=folder, env=env, timeout=30)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output-dir", type=Path, help="also emit the fresh comparison tables here")
    args = parser.parse_args()
    with TemporaryDirectory(dir=os.environ.get("TMPDIR", "/var/tmp")) as work:
        raw = capture(Path(work))
    final = raw.index(b"\nstatus role result prompt title original copied\n")+1
    material = raw.index(b"\nthread message body quotes id source name mime size content\n")+1
    for name, table in (("rewind.kn", raw[:final]), ("rewind_final.kn", raw[final:material]),
                        ("rewind_material.kn", raw[material:])):
        assert table == (HERE/"reference"/name).read_bytes(), name
        if args.output_dir:
            with (args.output_dir/name).open("xb") as output:
                output.write(table)
    print("rewind: fresh Rust desktop pages, stale point, prefix, files, quotes, stop and failure match")
