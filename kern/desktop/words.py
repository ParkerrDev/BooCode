"""Pack the locked ICU4X vocabulary for local word navigation."""
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

HERE = Path(__file__).resolve().parent
TREE = Path(os.environ["KERN_TREE"])
sys.path.insert(0, str(TREE))
from rune.word.lexicon import lexicon
from rune.word.test_word import VOCAB


def flags():
    if deps := os.environ.get("P3_DESKTOP_DEPS"):
        libraries = list(Path(deps).glob("lib*.rlib"))
    else:
        output = subprocess.check_output(
            ["cargo", "test", "--locked", "--offline", "-p", "omarchycode-desktop",
             "--no-run", "--message-format=json-render-diagnostics"], cwd=HERE.parents[1])
        records = map(json.loads, output.splitlines())
        libraries = [Path(file) for row in records if row["reason"] == "compiler-artifact"
                     for file in row["filenames"] if file.endswith(".rlib")]
    for name in ("icu_segmenter", "icu_provider"):
        lib, = [path for path in libraries if path.name.startswith("lib" + name + "-")]
        yield from ("--extern", f"{name}={lib}", "-L", f"dependency={lib.parent}")


def prepare():
    target = HERE / "build/desktop.words"
    target.parent.mkdir(exist_ok=True)
    if target.exists() and sha256(target.read_bytes()).hexdigest() == VOCAB:
        return
    with TemporaryDirectory(dir=target.parent) as folder:
        exe = Path(folder) / "export"
        subprocess.run(["rustc", "+stable", "--edition=2024", *flags(),
                        TREE / "rune/word/dictionary.rs", "-o", exe], check=True, timeout=90)
        words = lexicon(exe)
        if sha256(words).hexdigest() != VOCAB:
            raise ValueError("word dictionary differs from the locked Rune vocabulary")
        tmp = Path(folder) / "desktop.words"
        tmp.write_bytes(words)
        tmp.replace(target)


if __name__ == "__main__":
    prepare()
