"""Build a relocatable Linux terminal directory from a clean compiler output."""
from hashlib import sha256
import os
from pathlib import Path
from shutil import copyfile
from struct import unpack_from
from subprocess import run
import sys
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
TOOLS = ("viewer", "terminal", "session", "store", "projects", "picker", "rewind",
         "statistics", "durable", "watch", "provider", "receipt")
NOTICES = {"LICENSE.rune": "rune/LICENSE", "UNICODE-LICENSE.txt": "text/UNICODE-LICENSE.txt"}


def machine(image):
    # Metal emits static little-endian ELF64 programs, including position-independent ones.
    if len(image) < 64 or image[:7] != b"\x7fELF\x02\x01\x01":
        raise ValueError("expected an ELF64 program")
    kind, cpu, _, entry, offset = unpack_from("<HHIQQ", image, 16)
    stride, count = unpack_from("<HH", image, 54)
    if kind not in (2, 3) or cpu not in (62, 183) or stride != 56 or offset + count * stride > len(image):
        raise ValueError("unsupported program header")
    executable = False
    for i in range(count):
        tag, flags, pos, address, _, size = unpack_from("<IIQQQQ", image, offset + i * stride)
        if tag in (2, 3):
            raise ValueError("dynamic loader or dependency table")
        if tag == 1 and pos + size > len(image):
            raise ValueError("truncated executable")
        if tag == 1 and flags & 1 and address <= entry < address + size:
            executable = True
    if not executable:
        raise ValueError("missing executable entry point")
    return cpu


def manifest(directory):
    if {p.name for p in directory.iterdir()} - {"SHA256SUMS"} != set(TOOLS).union(NOTICES):
        raise ValueError("unexpected terminal bundle contents")
    machines, rows = set(), []
    for name in (*TOOLS, *NOTICES):
        path = directory / name
        if path.is_symlink() or not path.is_file() or os.access(path, os.X_OK) != (name in TOOLS):
            raise ValueError(f"invalid bundle member {name}")
        data = path.read_bytes()
        if name in TOOLS:
            machines.add(machine(data))
        rows.append(f"{sha256(data).hexdigest()}  {name}\n")
    if len(machines) != 1:
        raise ValueError("mixed CPU targets")
    return "".join(rows)


def package(build, destination, *, arm=False):
    tree = Path(os.environ["KERN_TREE"])
    with TemporaryDirectory(dir=destination.parent) as temp:
        stage = Path(temp) / "terminal"
        stage.mkdir(mode=0o700)
        for name in TOOLS:
            copyfile(build / (name + ".arm" if arm else name), stage / name)
            (stage / name).chmod(0o700)
        for name, source in NOTICES.items():
            copyfile(tree / source, stage / name)
        (stage / "SHA256SUMS").write_text(manifest(stage))
        if os.path.lexists(destination):
            raise FileExistsError(destination)
        stage.rename(destination)


def main(destination):
    if os.path.lexists(destination):
        raise FileExistsError(destination)
    destination.parent.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(dir=destination.parent) as tmp:
        build = Path(tmp)
        run([sys.executable, "-B", HERE / "build.py", build / "terminal"], check=True)
        package(build, destination)
    print(destination / "viewer")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        raise SystemExit("usage: bundle.py NEW_DIRECTORY")
    main(Path(sys.argv[1]).absolute())
