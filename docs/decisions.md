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
