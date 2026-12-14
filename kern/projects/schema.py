"""Derive only table and column names from a disposable Rust import."""
import os
from pathlib import Path
import sys

sys.path.insert(0, os.environ["KERN_TREE"])
from forms.storage import decode
from forms.table import NAME


def schemas(directory):
    images = sorted(directory.glob("*.ktb"))
    if len(images) != 87:
        raise ValueError("Expected 87 imported schemas")
    yield "  # Derived by schema.py from the Rust importer. No row values."
    yield "  proc init_schemas() {"
    for image in images:
        name = image.stem
        columns = " ".join(decode(image.read_bytes()).columns)
        if not NAME.fullmatch(name) or len(columns) > 1024:
            raise ValueError("Unsupported schema")
        yield f'    init_schema(put(want,0,"{name}"),put(query,0,"{columns}"));'
    yield "    return 0;"
    yield "  }"


if __name__ == "__main__":
    print(*schemas(Path(sys.argv[1])), sep="\n")
