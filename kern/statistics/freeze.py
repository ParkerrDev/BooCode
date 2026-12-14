"""Generate deterministic Rust answers and only the three tables the query needs."""
from pathlib import Path
import shutil
import subprocess
import sys

HERE = Path(__file__).resolve().parent
BIN, WORK = (Path(arg).resolve() for arg in sys.argv[1:])
OUT = WORK / "reference"
STATE = WORK / "state"
OUT.mkdir()
(WORK / "project").mkdir()
(WORK / "home").mkdir()


def run(name, *args, zone="UTC"):
    env = dict(TZ=zone, HOME=str(WORK / "home"), TMPDIR=str(WORK), PATH="")
    return subprocess.run([BIN / name, *args], cwd=WORK / "project", env=env, timeout=30,
                          stdout=subprocess.PIPE, check=True).stdout


run("statistics_reference", STATE)
cases = HERE / "reference/cases.txt"
shutil.copyfile(cases, OUT / "cases.txt")
for line in cases.read_text().splitlines():
    case, span, now, zone = line.split()
    result = run("statistics_reference", STATE, span, now, zone=zone)
    (OUT / f"{case}.out").write_bytes(result)
run("store_import", STATE / "state.db", WORK / "import")
(OUT / "store").mkdir()
for name in ("messages", "reply_context", "reply_usage"):
    shutil.copyfile(WORK / f"import/{name}.ktb", OUT / f"store/{name}.ktb")
