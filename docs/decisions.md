# Decisions

## Use the same store for each interface

The starting checkout contained an icon and README at 6142e40. The running
T3 installation has its own SQLite schema, attachments and provider state.
Opening that database read-write would tie the new app to a running server's
migrations. Keep it separate. Import history explicitly and retain source IDs.

## Own each turn once

An editable transcript, reusable prompts and child tasks must agree on which
text the provider saw. Record the prompt and running state together. Keep
revisions and project ownership in SQLite. Finish each turn transactionally.
A file lock distinguishes an interrupted writer from another live interface.
Use one provider runner across terminal, desktop and phone. Launch fixed
argument vectors with bounded input and output. Keep credentials outside
the catalog. Treat shared settings as data, never executable commands.

## Follow desktop sources

Omarchy already collects subscription windows, handles account sign-in and
launches crash investigations through its agent command. Use the collector's
files and preserve unknown data. Keep key and launch changes in user space.
Use Rust for desktop and terminal logic and platform bindings where required.

## Keep a working migration path

Use the installed T3 CLI when the user chooses a T3 action. The local T3
v2 database is read-only during imports. Never mirror a running turn into a
second provider. A worktree starts from HEAD and registers as a separate
single-root project. This keeps other folders out of the new checkout.

## Preserve inputs when work crosses a boundary

- Record a parent message boundary at delegation. Otherwise later parent
  turns can silently become context for a different provider.
- Signal prompt persistence before launching a provider. A terminal send
  rejected before commit must return to the draft.
- Monitor the configured usage files and an availability marker. A static
  list of collector files misses custom accounts and disabled profiles.
- Track the bar addition. Undo can then remove the installation's changes
  without needing a working application binary or removing an existing widget.
- Reap a failed MCP server on both pipe failures and EOF. The first event
  wins a race and the reported error should retain the server's exit status.

## Theme ownership

Use the Omarchy symbol's original grid and a white command prompt in its
center. The accent follows the system while the center stays legible. A
single Rust palette supplies desktop, terminal and the authenticated phone
workspace. Pure black uses the OpenAir neutral colors. Launchers follow
Omarchy through its theme hook regardless of the local app preference.

## Keep sync cursors and conflict checks inside the store

- The snapshot truncates the catalog at 100 entries. Pulling that list after
  a long disconnection loses older prompts. Page by the catalog's increasing
  ID, including moves when a prompt is reused. Import without touching the
  order of duplicates so peers can finish exchanging changes.
- Reading and then saving settings in separate transactions lets a remote
  write erase a simultaneous local change. Compare the expected state inside
  the write transaction and use the same validation as a local save.
- Messages imported from T3 can exceed the size allowed for new prompts.
  Distinguish archival data from text accepted for execution.

## Preserve T3 checkout identity and attachment ownership

- A T3 thread can name a worktree that differs from the project root. Give
  each distinct checkout one project so provider, review and child operations
  share a directory. Retain missing paths for history. A missing directory
  must stop execution rather than falling back to another checkout.
- Exclude deleted projects and conversations at the source join. An absent
  destination or reused ID must not silently drop or misroute messages.
- Import attachment metadata with the owning message, even if it has no
  text. Only an explicit archive request reads files. Resolve a bounded
  opaque ID against regular files in the adjacent attachments directory.
  Never treat the human-readable name as a path. Store bytes transactionally
  and export only to a new user-chosen file.
- Separate imported activity from agent context. Completed commands, failures
  and earlier approval requests are history. Import cannot schedule actions.

## Restore terminals and desktop windows independently

- Opening a second terminal used to overwrite the global pane list. Reuse
  the desktop's slot reservation and atomic persistence for both clients.
  The first window in each client may update shared thread order. Saved
  drafts take priority over a reordered list. Explicit thread arguments
  must not replace a previous session's unsent text.
- The terminal computed geometry separately from its focus and reload rules.
  Use one geometry calculation for both drawing and hit testing. Store ratios
  rather than pixel widths so a narrow terminal still has usable panes.
- Terminal input used to have only a send path. Give edits their own state
  so Enter never sends an edit and dismissing it restores the existing draft.
  Check the original text at save time to detect edits by another client.
- Ctrl+P used to return the first matching prompt. Let the user search and
  select among results, and expose infrequent actions through Ctrl+K.

## Own the revision a user saw

- Comparing only the original text misses an edit followed by another change
  back to that same text. Increment a version on every body change, including
  undo. Capture the version when opening a form. Check it in the write
  transaction before editing from the GUI, TUI or phone.
- A page limit before filtering hid older messages and prompts. Apply search
  in SQLite and limit the returned matches. Refresh the terminal menu before
  accepting input even when search and Enter arrive in the same event batch.
- A descriptor inherited briefly while another thread launches a process can
  keep a lock alive after the owner closes its handle. Unlock local session,
  profile and task files explicitly when the guard drops.

## Read conversations a page at a time

- Use the first visible message ID as the exclusive upper bound for the
  previous page. New messages can arrive on another device while the reader
  is looking back. A numeric offset would move the page during that read.
- Keep a bounded trail of page boundaries for Newer. A new phone view or a
  send starts at the latest page. Refresh and edits keep the current boundary.
  A desktop pane stores that boundary with its reading position on quit.
- The phone reads the turn and the page in one transaction. Stop permission
  still depends on ownership of the exact turn. A fixed accessibility frame
  clips the scrolling rows in screen coordinates so iOS can see the visible
  text and controls at the end of long lists.

## Keep upstream decisions and conversation branches independent

- Check a port against its exact tree object and publish its commit ID.
  A rename could hide a protected deletion in a name-only patch. Testing
  in the writer's working directory could include ignored build inputs.
  Materialize only the checked tree in a private directory for CI.
- Queue historical upstream commits by full repository and hash. Sharing
  their queue with the live feeds avoids repeated reviews while preserving
  the feed checkpoints. A decision is specific to one reviewed commit.
- Keep conversation lineage separate from delegation. The existing parent
  field grants a child access to some of its parent's context. Reusing it
  for forks could reveal messages after the fork or feed back later edits.
  A branch needs a stable prefix, its own model and folder selection, and
  fresh execution state. Retrying a reply starts at its preceding prompt.
- Preserve discarded edits separately from the undo stack. Deleting the
  last revision on undo used to discard the only copy of the edited reply.
  Keep undo and redo conditional on the displayed version. A resend creates
  a separate conversation. Changing the visible transcript never runs tools.
