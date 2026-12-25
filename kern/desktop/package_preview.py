"""Copy a native Linux preview and its matching read-only assets to a new directory."""

import argparse
from hashlib import sha256
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent


def package(build, target, arm):
    source = build / ("desktop.arm" if arm else "desktop")
    names = ("session", "projects", "store", "send", "durable", "watch", "provider", "receipt", "preview-wire", "local-echo", "open-files",
             "accounts", "limits-live", "limits-host")
    workers = {name: build / (name + (".arm" if arm else "")) for name in names}
    header = source.read_bytes()[:20]
    if header[:6] != b"\x7fELF\x02\x01" or int.from_bytes(header[18:20], "little") != (183 if arm else 62):
        raise ValueError("expected a native Linux ELF for the selected architecture")
    segments = subprocess.check_output(["readelf", "-lW", source], env={"LC_ALL": "C"}, timeout=5)
    if b"INTERP" in segments or b"DYNAMIC" in segments:
        raise ValueError("preview must be standalone")
    for name, worker in workers.items():
        if worker.read_bytes()[:20] != header:
            raise ValueError(f"{name} does not match the desktop architecture")
        segments = subprocess.check_output(["readelf", "-lW", worker], env={"LC_ALL": "C"}, timeout=5)
        if b"INTERP" in segments or b"DYNAMIC" in segments:
            raise ValueError(f"{name} must be standalone")
    if target.exists():
        raise FileExistsError(target)
    checkout = os.environ.get("P3_RUNE_ROOT")
    if checkout:
        root = Path(checkout)
    else:
        root, = (Path.home() / ".cargo/git/checkouts").glob("rune-*/30b9bd6")
    licenses = {
        "Inter": root / "crates/rune/assets/Inter-LICENSE.txt",
        "Liberation": Path("/usr/share/licenses/ttf-liberation/LICENSE"),
        "Noto": Path("/usr/share/licenses/noto-fonts/LICENSE"),
        "word": Path(os.environ["KERN_TREE"]) / "rune/word/NOTICE",
    }
    with tempfile.TemporaryDirectory(dir=target.parent) as folder:
        stage = Path(folder) / "app"
        stage.mkdir(mode=0o700)
        exe = stage / "p3-metal"
        shutil.copyfile(source, exe)
        exe.chmod(0o700)
        for name, worker in workers.items():
            shutil.copyfile(worker, stage / name)
            (stage / name).chmod(0o700)
        for ext in ("faces", "art", "strokes", "glyphs", "keys", "lex", "scene", "workspace"):
            shutil.copyfile(build / f"desktop.{ext}", stage / f"p3-metal.{ext}")
        if (build / "desktop.words").is_file():
            shutil.copyfile(build / "desktop.words", stage / "p3-metal.words")
        for name, path in licenses.items():
            shutil.copyfile(path, stage / f"LICENSE.{name}")
        for name in ("rune", "tiny-skia", "highlights", "NotoEmoji"):
            shutil.copyfile(build / f"LICENSE.{name}", stage / f"LICENSE.{name}")
        shutil.copyfile(HERE / "PREVIEW.md", stage / "README.md")
        entries = (f"{sha256(p.read_bytes()).hexdigest()}  {p.name}\n" for p in sorted(stage.iterdir()))
        (stage / "SHA256SUMS").write_text("".join(entries))
        stage.rename(target)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("build", type=Path)
    parser.add_argument("target", type=Path)
    parser.add_argument("--arm", action="store_true", help="take the ELF from an Arm replay build")
    opts = parser.parse_args()
    package(opts.build, opts.target, opts.arm)
