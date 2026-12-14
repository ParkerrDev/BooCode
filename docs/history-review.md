# History import review

## Decisions

- Keep T3 preferences separate from session recovery. A desktop session
  owns the open panes and drafts. Early decoding of optional settings
  could discard access to a valid session if one preference was unreadable.
  Restore the session first and read imported preferences once per window.
  Keep the selected model and effort in the picker even if discovery is
  offline. Reconfirming a custom model previously cleared its saved effort.
- Require a private destination for the raw configuration snapshot.
  Store creation sets the directory mode only for newly created paths.
  An existing shared directory with a readable database would expose
  private settings. Reject it before opening the migration transaction.
- Keep T3 historical connections separate from live delegation. Imported
  jobs have no current permission grant or shared context. Resolve linked
  threads by ID when opening history so an old link survives the sidebar
  limit. Track source update times, with terminal states protected when
  an older T3 format omitted the timestamp. This keeps older snapshots
  from reverting completed tasks to running.

- Stream messages independently of the display page size. Keep a bounded
  import of up to one million rows per conversation. Let the existing read
  cursors page through long conversations.
  - The importer rejected a 4,097th source row, including skipped rows.
    One long conversation could roll back every other project. A transcript
    larger than 32 MiB can already be read in successive pages.
- Resolve the destination checkout once. Count only threads that use a
  distinct checkout. A repeat import may move untouched history from the
  original project to its checkout.
  - The import report counted any worktree path, even the project root.
    The insertion code made a different decision using the same SQL column.
  - The existing child and local message checks protect delegated work.
    Conversation branches record their origin separately. Check that
    relationship too before moving their source to a different project.
    A locally selected folder, a local revision or an assignment to receive
    a repository's CI failures can still be stranded by a move. Refuse
    that move and preserve the existing project.
- Apply one attachment limit to the combined references on a message.
  - Checking each incoming list independently allowed a second import to
    add references beyond the 128 files the reader could reach. Duplicate
    references could inflate file counts. Count identical references once
    in source order. Reject conflicting metadata or excessive lists before
    committing any part of the import.
- Keep the store's existing prompt validator and versioned catalog triggers.
  - The validator excludes archived text unsuitable for a provider from
    new entries, search and sync. Test a version 1 upgrade, edits, undo and
    cursor advancement so a stale entry cannot hide a later valid prompt.

## Rechecked safeguards

The archive checks file names, types and byte counts. The migration suite
covers missing checkouts and repeat imports with a delegated child.
The workspace suite covers independent terminal and desktop session
reservations and recovery after a failed save.

## Verification

The 11 migration tests and three related workspace tests passed on Linux
with disposable local databases. The long-history fixture exceeds both
4,096 messages and 32 MiB. It checks every reply in order, finds the file on
the oldest message and repeats the import with zero new messages. Formatting
and strict Clippy passed for the affected targets.
