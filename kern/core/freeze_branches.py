"""Read only disposable Rust checkpoints. Freeze canonical rows and committed changes."""
import os
from pathlib import Path
import sqlite3
import sys

STORE = Path(__file__).resolve().parents[1] / "store"
sys.path[:0] = [os.environ["KERN_TREE"], str(STORE)]
from forms.log import MAGIC, record
from forms.storage import decode, encode
from forms.table import Table
from freeze_revisions import delta

TABLES = frozenset("""
threads messages thread_models thread_effort thread_folders thread_speed
conversation_branches thread_merges message_versions context_versions revisions
prompts provider_transfers transfer_details prompt_models message_citations
attachments reply_turns live_turns
redo_edits organization_plans github_links panes
""".split())


def snapshot(db, schema):
    images, unchanged = {}, {}
    for name, columns in schema.items():
        fields = ",".join(f'"{c}"' for c in columns)
        rows = tuple(db.execute(f'SELECT {fields} FROM "{name}" ORDER BY 1'))
        if name in TABLES:
            images[name] = encode(Table(columns, rows))
        else:
            unchanged[name] = rows
    if images.keys() != TABLES:
        raise ValueError("branch table missing from store reference")
    return images, unchanged


def freeze(source, out):
    schema = {p.stem: decode(p.read_bytes()).columns
              for p in sorted((STORE / "reference/store").glob("*.ktb"))}
    before = None
    with (out / "expected.ktl").open("wb") as log:
        log.write(MAGIC)
        for path in sorted(source.glob("*.db")):
            db = sqlite3.connect(path.as_uri() + "?immutable=1", uri=True)
            try:
                after, rest = snapshot(db, schema)
            finally:
                db.close()
            if before is None:
                for name, image in after.items():
                    (out / f"{name}.ktb").write_bytes(image)
                untouched = rest
            elif rest != untouched:
                raise ValueError(f"unexpected writes in {path.name}")
            else:
                log.write(record(delta(before, after)))
            before = after


if __name__ == "__main__":
    freeze(Path(sys.argv[1]), Path(sys.argv[2]))
