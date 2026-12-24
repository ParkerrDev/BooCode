"""Clear the imported sample conversations before installing other threads."""
from forms.storage import decode, encode
from forms.table import Table


def empty_conversations(db):
    # Leave the project roots and unrelated data, including prompts, intact.
    for name in ("attachments", "bs_sessions", "context_versions", "github_links",
                 "handoffs", "message_citations", "message_versions", "messages",
                 "organization_plans", "panes", "redo_edits", "revisions",
                 "t3_thread_state", "thread_effort", "thread_folders", "thread_models",
                 "thread_speed", "threads"):
        path = db / (name + ".ktb")
        data = decode(path.read_bytes())
        if data.rows:
            path.write_bytes(encode(Table(data.columns, ())))
