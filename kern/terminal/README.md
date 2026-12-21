# P3 Code terminal

The terminal opens an explicit local workspace read-only by default.
An optional composer saves private drafts and [file copies](#attach-files-to-a-draft). Both modes leave
sending disabled. A separate opt-in enables direct turns,
[queued follow-ups with files](#files-on-queued-prompts) and
[retries with archived files](#retry-with-archived-files).
The last saved pane has focus. Supply one through four
distinct positive thread IDs to choose a different order. Without a
layout it opens the newest thread, or shows an empty screen with a reload
shortcut. Opening, closing and resizing panes are local to this process.
In an editor, confirming [Rewind](#rewind-transaction) creates a branch
and replaces the selected pane in the saved workspace. Confirming a
[launch setting](#first-request-and-launch-settings) changes how future
turns start in this workspace. The [provider picker](#change-providers)
can switch a blank thread or branch a conversation for another provider.
You can [edit saved messages](#edit-a-saved-message) from either speaker
or [branch and retry](#branch-or-retry-a-message) in a new pane.
No mode discovers provider programs, accounts or a default project.

From the P3 root, build with the same Metal compiler as the store.
Metal was previously named Slop and Kern. The compiler accepts both the current
`./slop` command and the legacy `./kern` alias. Set `SLOP` to the
executable path before sourcing `kern/env.sh` to choose a build.
The existing `KERN` variable still works.

```sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
source kern/env.sh
bin/guard python3 -B kern/terminal/build.py
```

To build a standalone Linux terminal from the same shell, choose an
unused directory. The build refuses to replace an existing directory.

```sh
python3 -B kern/terminal/bundle.py target/p3-terminal
(cd target/p3-terminal && sha256sum -c SHA256SUMS)
target/p3-terminal/viewer STORE
```

The directory contains 12 static Metal executables, two license notices
and the checksums. Move the directory as a unit. The launcher finds the
tools beside it. It does not include an external provider or demo store.

The [native launcher](viewer.kn) opens a workspace read-only by default.
Use `--edit` for private drafts and attachments. You can also review and
create a workspace in either mode. The build uses Python. The native
terminal runs entirely in Metal on Linux with procfs mounted.

```text
kern/terminal/.build/viewer STORE [THREAD ...]
kern/terminal/.build/viewer --new-workspace /absolute/store
kern/terminal/.build/viewer --edit PRIVATE [--slot N] STORE [THREAD ...]
kern/terminal/.build/viewer --edit PRIVATE [--slot N] --new-workspace /absolute/store
```

Keep the executables together in a trusted directory. In addition to
`viewer` and `terminal`, the Usage screen uses `statistics` and workspace
creation uses `projects`. Include `session`, `store`, `picker` and `rewind`
for editing. An absolute invocation selects sibling tools in
the named directory. A relative invocation resolves the executable through
`/proc/self/exe`.

For delivery, keep the matching `durable`, `watch`, `provider` and
`receipt` executables beside the viewer. Rebuild all tools together.
The native launcher accepts Claude, Codex, Grok and OpenCode profiles
with an explicit absolute provider path. Ctrl+S starts a three-second
countdown. Ctrl+G can cancel it. The provider runs in the project and
can access its files. Use a trusted executable and project.

```text
kern/terminal/.build/viewer --edit PRIVATE [--slot N] --send PROFILE /absolute/executable [--preview] [--review-grok] STORE [THREAD ...]
```

Press Ctrl+F to attach a file. Enter saves a private copy and Esc returns
to the draft. Ctrl+S opens a review for attached drafts. Read to the end
and press Enter to confirm. The [file relay](file_relay.kn) also handles
queued copies, withdrawal and archived retries. [Staging](staging.kn)
uses a private directory under `/var/tmp` for each file delivery. The
viewer checks its identity before removing temporary files after the
watcher exits. An interrupted process may leave a staging directory.

The [reference adapter](test_host/) is test code. Tests create its entry
point inside disposable directories for comparison and failure injection.

The optional `--preview` flag shows provisional text and tool events.
[The stream reader](stream.kn) checks the accepted turn ID, frame
offsets and UTF-8 for each pane. Losing this optional pipe removes
the preview. Final responses still come from the store.

Grok alone accepts `--review-grok`. If using both options, put it
after `--preview`. [The permission reader](permissions.kn) receives
requests separately from the preview and verifies the ticket, expiry,
thread and pane. Ctrl+P opens the request. Ctrl+D denies it. Read to
the end before using Ctrl+L and a separate Ctrl+T to allow once.
A failed write consumes that decision. No automatic retries occur.

Choose a dedicated local directory outside the store for PRIVATE, under
a trusted parent that already exists. If PRIVATE exists, you must own it
and its mode must be 0700. Use slot 1 through 16 to resume a specific window. The
default is the first free slot, which can differ after other windows
close. The status line shows the selected slot. A locked slot refuses
a second writer. Reopen the same threads to see their saved drafts.

The adapter requires stdin and stdout on the same terminal. For automated
use, run the [check](check) below. It creates its own PTYs. The Rust
product and its existing terminal command remain available.

| Key | Action |
| --- | --- |
| Ctrl+O | Open Conversations. Type to filter by label, use arrows to select, Enter to open or focus, Esc to cancel. |
| Ctrl+K | Open the command list for Conversations, zoom, reload, Saved tools, Usage, Launch settings and, in an editor, Rewind, Providers, Saved prompts, Edit a message, Project drafts and New project. |
| Ctrl+E | [Reply](#reply-to-an-assistant-message), [edit a saved message](#edit-a-saved-message), inspect history or [create a branch](#branch-or-retry-a-message) in an idle editor. |
| Ctrl+B then u or y | Undo or redo a [private draft edit](#private-editor) in the current pane. |
| Ctrl+F | [Attach a file](#attach-files-to-a-draft) or remove a private copy, including while an accepted turn runs. |
| Ctrl+P | [Reuse a saved prompt](#reuse-a-saved-prompt) in an idle editor. |
| Ctrl+B then d | [Project drafts](#project-drafts) for the active conversation. |
| Ctrl+B then n | [Add a local project](#start-a-workspace-or-add-a-project) in an idle editor. |
| Ctrl+B then p | Review a provider change in an editor. |
| Ctrl+B then h | Inspect first-request measurements and choose launch modes. |
| Ctrl+B then s | Open [Usage](#usage) for the workspace. |
| Ctrl+B then t | Inspect saved tool calls in the focused conversation. |
| Ctrl+B then r | Review the last saved text turn in an editor. |
| Tab | Focus the next pane, wrapping at the last. |
| Ctrl+B then 1 through 4, o or z | Select by position, cycle or zoom. Ctrl+Z also toggles zoom. |
| Ctrl+B then arrows or 0 | Change the split by five percentage points between 20 and 80 percent, or reset both axes. |
| Home, End | Top of the current page or latest transcript. |
| PgUp, PgDn | Move four wrapped lines. At a boundary, go to the adjacent page. |
| Ctrl+B then PgUp or PgDn | Go straight to an older or newer page. |
| Ctrl+R | Reload the snapshot outside review. On the last page of a Rewind review, confirm the branch. |
| Ctrl+W | Close the current pane. Closing the last one exits. |
| Ctrl+Q | Exit and restore the terminal. Ctrl+C also exits in the viewer. |

## AArch64 terminal replay

Run `bin/guard kern/terminal/check --arm` on x86-64 Linux with
`qemu-aarch64-static` and the SlopLang cross compiler. The check builds
temporary AArch64 executables for the terminal and its helpers. Python
still drives the terminal and the offline provider fixtures on the host.

The private snapshot read check uses Linux process counters. For emulated
sessions it first measures the same launcher in timer mode, subtracts the
four input bytes from that measurement and uses the remainder as startup
overhead. Timer mode opens no snapshot. The byte limits and assertions
on the actual snapshot and log stay the same.

## Edit a saved message

In either editing mode, press **Ctrl+E** or choose **Edit a message**
from Ctrl+K. This edits the saved conversation used for future turns.
It leaves the unsent draft and selection in place, never starts a
provider and never reruns or reverses earlier tools. A saved user edit
also updates the reusable prompt catalog. An assistant edit stays out
of that catalog. Finish sends and settle queued work first.

1. Search the current thread by body or speaker. Type **You** to find
   your prompts or the provider name for replies. Both searches also
   match body text. Matching folds ASCII case and takes punctuation
   literally. Ctrl+G clears the query. Ctrl+R refreshes the list.
2. Use Up and Down to choose a message. PgDn and PgUp move between
   older and newer pages. Home returns to the newest page. Enter opens
   the selected message in a separate editor.
3. Use the normal draft movement and selection keys. Ctrl+J inserts
   a line break. Ctrl+U clears the editor. Press **Enter** by itself to
   save. Esc cancels the edit and returns to the list.
4. To inspect earlier versions while editing, press Ctrl+R. Left moves
   further back, Right moves forward and PgUp or PgDn scrolls the text.
   Esc returns to the unsaved edit.
5. From the **list**, Ctrl+U previews Undo and Ctrl+Y previews Redo.
   Review the replacement and press Enter separately to confirm, or
   Esc to cancel. A new edit after Undo clears the redo history.

On a conflict, the attempted edit stays on screen. Esc discards it.
Press Ctrl+R in the list to load the latest saved version. If confirmation
is lost, reopen the terminal and check history before sending. Restart
never retries an edit. Only the ordinary composer has private recovery.
Unsaved message edits are lost on exit.

The [picker](revision.kn) needs at least 40 by 8 cells. It accepts a
512-byte query, excludes error rows and lists up to 250 results or 32 MiB
of bodies per page. The detached editor accepts 128 KiB for a user message
and 2 MiB for a reply. It uses the same grapheme boundaries as the draft
editor. Adjacent ASCII bytes use a short path except after CR, preserving
CRLF. Rune handles non-ASCII boundaries. All movement is logical.
Attachment and citation data cannot be edited here.

The [terminal](revision_io.kn) writes the replacement and original bytes
through a pipe to its own [picker helper](revision_store.kn). The helper
locks the delivery slots under the supplied private directory. It checks
workspace, project, thread, message, role, version and exact text under
the store write lock. Undo and Redo also check the resolved history text.
The shared store planner builds a single transaction. The terminal checks
the returned message ID and version before acknowledging publication.
An interrupted preview commits nothing. A missing final acknowledgement
blocks further edits and sending for this session. Use the same private
directory across local clients to coordinate pending sends.

[Revision tests](revision_test.py) compare 13 search pages and 12 edit,
undo and redo results against the [Rust fixture](reference/revision.out).
They check both roles, revision bodies, catalog order, stale previews,
full-size messages, competing writers, compaction, terminal restoration
and interrupted exchanges. The guarded terminal check runs them.

### Measure saved messages

After building the terminal, use a fresh directory for each run.

```sh
work=$(mktemp -d "$TMPDIR/messages.XXXXXXXX")
ln -s "$PWD/kern/terminal/.build" "$work/.build"
bin/guard python3 -B kern/terminal/freeze.py "$work" --measure-messages
bin/guard python3 -B kern/terminal/revision_test.py "$work" --measure
```

Both use 523 messages and report medians over 20 opens, misses and
versioned edits after three warmups. The Rust timer covers store calls.
The Slop timer includes pipe I/O, rendering, frame decoding and the
transcript refresh after a save. The separate 2 MiB case measures
opening the editor from a populated list and replacing the last ASCII
byte over ten samples after three warmups. Neither measures emulator
painting or a network service. The directory contains disposable data.

## Reply to an assistant message

In an idle editor, press **Ctrl+E**, select a response and press
**Ctrl+P** by itself. The terminal puts a Markdown quote above the
current draft. It preserves all your text, including the selection
contents, and keeps any attached files in place. The caret moves to
the end. You can keep typing or undo with **Ctrl+B** then **u**.
Nothing is sent. Outside the message list, Ctrl+P still opens saved
prompts.

Reply uses the same Slop formatter as the desktop. It trims outer
whitespace, quotes up to 600 Unicode scalars, adds an ellipsis when
text remains and leaves a blank line before the original draft. This
is plain text. Editing the source later leaves the quote untouched.

The terminal checks the workspace, project, thread, assistant role,
message ID, version and complete body under a shared store lock. The
reader gets the source text alone. A missing or changed response leaves
the draft untouched. Press **Ctrl+R** in the list to refresh and select
again. Blank responses, user messages, bodies over 2 MiB and results
over the 128 KiB draft limit cannot be quoted.

### Verify Reply and draft history

Run from the repository root with the compiler environment loaded.
The temporary directory holds only synthetic workspaces and programs.

```sh
source kern/env.sh
work=$(mktemp -d /var/tmp/p3-reply.XXXXXXXX)
bin/guard python3 -B kern/terminal/build.py "$work/.build/terminal"
bin/guard python3 -B kern/terminal/reply_test.py "$work"
timing=$(mktemp -d /var/tmp/p3-quote.XXXXXXXX)
ln -s "$work/.build" "$timing/.build"
bin/guard python3 -B kern/terminal/reply_test.py "$timing" --measure
```

The tests use the desktop Rust captures for Reply and edit history.
One Backspace action restores the base letter after removing its
grapheme to reproduce the desktop's scalar deletion. The suite also
tests changed sources, incomplete reader responses, draft limits,
pane removal and one reviewed attachment send to a local fixture.

The timer measures key to decoded frame, including private recovery.
It excludes terminal painting. It starts each Reply with the list open.
Use `--typing` with a separate directory and an older build for the
same typing workload. Both measurements skip three warmups. To compare
the two builds under similar load, keep a second build of the previous
terminal with its helpers. From the same shell, set `previous` to the
absolute path of the earlier terminal executable and run the comparison.

```sh
pair=$(mktemp -d /var/tmp/p3-pair.XXXXXXXX)
ln -s "$work/.build" "$pair/.build"
bin/guard python3 -B kern/terminal/reply_test.py "$pair" --paired "$previous"
```

Each editor receives six warmups and 100 measured packets per case.
The pair alternates first place on every packet. Compare every frame
and the saved selection and text after each block. The
[measurement tables](../../docs/terminal-reply-timings.kn) record times
in microseconds. The signed change is the median within pairs.
Negative means the build with undo was faster.

To compare just the Slop quote formatter and history on Linux x86-64
and emulated ARM64, install QEMU user mode and run the following with
the compiler environment loaded.

```sh
bin/guard make -C "$KERN_TREE" -j2 cross
bin/guard python3 -B kern/terminal/reply_cross.py
```

This probe uses pane four and checks the resulting text, byte count and
directed selection after insertion, undo and redo. It excludes the
workspace check, the terminal event loop and filesystem operations.
The full check above exercises those paths on the host.

## Branch or retry a message

Press **Ctrl+E**, select a user message or reply and press Enter. The
editor starts with the saved text. Change it here if you want a different
version. At this point **Enter saves over the selected message**. Choose
one of these shortcuts to keep the original conversation intact.

| In the message editor | Result after review |
| --- | --- |
| Ctrl+B | Copy the conversation through this message into a new pane. Apply any edit to the copy. |
| Ctrl+S on a user message | Copy everything before that message. Put the edited or original prompt in the new pane as a private draft. |
| Ctrl+S on an unchanged reply | Find the preceding user prompt and copy the conversation up to it. Restore that prompt as a private draft. |

The review shows the proposed thread ID. Use PgUp and PgDn to inspect
the text, or End to jump to the last page. Esc returns to your edit.
On the last page press **Enter separately** to create the branch.
This saves the current pane order with the new pane last. If you changed
the panes locally, review calls out that change. Tab switches between
open panes. To revisit a closed branch, press Ctrl+O and search for its
thread number. You can also supply the ID at startup.

**No message goes out when the branch opens.** With delivery enabled,
press Ctrl+S again in the new composer. Text starts the countdown.
An attached prompt opens a separate file review first.
Ctrl+G cancels the countdown. The original draft and its selection stay
with their conversation. Only a submitted retry enters the prompt catalog.
Branching a saved user edit follows the store's normal catalog rules.
Neither action replays tools or rolls back files on disk.

Finish active work first. Review requires an editor, at least 56 columns
by 9 rows, and a free pane. Ctrl+W closes the current pane. To keep an
edited reply, branch it first. Regeneration uses the preceding prompt,
even when several assistant messages follow it. Retry refuses local
`/brain` and `/github` commands and text above
128 KiB. Branches retain copied files and citations. The detached editor
accepts replies up to 2 MiB.

The [terminal](fork_io.kn) passes text through pipes. The
[helper](fork_store.kn) uses the same branch planner as the store. Under
the write lock it checks the workspace, saved panes, thread, provider,
context, message versions, original bytes and proposed changes against
the preview. The comparison includes the private retry text, even though
that text stays out of the shared transaction. A mismatch leaves the edit
open. Esc to the list, then Ctrl+R to refresh. Repeated Enter after a
refusal cannot overwrite the original.

### Retry with archived files

Use Ctrl+E to find a saved prompt or reply. Open the message, then use
Ctrl+S. Review the text and file list before opening the new branch.
The terminal uses the copies already stored with the original prompt.
Moving or deleting the original disk files has no effect.

Press **Ctrl+F**, then **Tab** with the path empty to choose saved files.
All files start checked. Use Up and Down to select a row and Space to
toggle it. Home and End jump to the first and last file. Ctrl+A includes
all saved files. Ctrl+D leaves them all out. Tab returns to the path.
Esc returns to the draft. Each change is saved locally as you make it.

In the path view, type a file path and press Enter to attach a new
copy. Up and Down select an addition. Ctrl+D and a separate Enter remove
that copy. Changing the saved list leaves additions in place. To send
only the text, leave all saved files unchecked and remove any additions.
These controls leave the original message and its files intact.

Edit the new draft as usual. With delivery enabled, Ctrl+S shows the
provider, destination, prompt, filenames, types and sizes. Use PgDn
or End to reach the last page. Press Enter separately to start the
three-second countdown. Esc returns to the draft. Ctrl+G cancels the
countdown. Reopening a draft requires a fresh review. Only the first
turn on that branch carries the reviewed files. A failure after the
store accepted the turn still counts. Retry that saved prompt if needed.

The review lists the included **Saved files** in original order, then
**Added files** in attachment order. Repeated names get separate numbers.
A text-only retry explicitly asks you to confirm sending just the text.
The slot's private [file table](../watch/README.md#add-files-to-a-retry)
holds exclusions and the new files. The [receipt](../store/README.md#terminal-retry-receipts)
links them to the branch. In a disputed recovery, Ctrl+K exports only the
text. Any changed original can block delivery, even an unchecked one.
If the retry has expired, remove additions first. Ctrl+D and Enter
in the path view clear the outdated choices when prompted.

Limits apply to all four built-in providers. Use up to 100 files
across both lists with local bytes, original lowercase hexadecimal source tokens
and valid UTF-8 basenames. Images can use up to 10 MiB each. All files,
prompt, ticket and row data must fit one 16 MiB log frame. Release can
fail before launch when the frame or store is full. The terminal
refuses a retry containing unavailable files. Rust skips some unavailable
rows. Restoring the selection on a different device remains open.
The [watcher](../watch/README.md#reviewed-retry-files) describes staging
and cleanup after interruption.

### Recover an interrupted retry

Reopen the workspace with the **same private directory and slot**.
If another terminal has taken the slot, close that session or select the
original one with `--slot N`. Restart never sends a retry.

Before the branch can commit, the session saves the exact prompt in a
private recovery file. The branch, pane order and a random receipt then
commit together. The [terminal](retry.kn) checks that receipt, branch
origin, message version, provider, history and private editor on reopen.
With matching evidence it restores the draft once, even if its pane
is closed. Use Ctrl+O and the displayed thread number to revisit it.

If the branch cannot be verified, a separate review keeps the text
out of the composer. This can happen if another window used the proposed
thread number, a reply arrived or the save stopped before publication.

| During recovery | Result |
| --- | --- |
| Ctrl+Q | Keep the pending record and quit. |
| Ctrl+K, then Enter | Save the exact UTF-8 text to a new owner-only file in the private directory and resume editing. |
| PgDn or End, then Ctrl+D and Enter | Discard this pending retry from the last review page. Keep all conversations and existing drafts. |
| Esc | Cancel the pending choice. |

Private copies use `WORKSPACE.terminal.SLOT.retry.N.txt`. The session
skips existing files. The screen escapes control characters. A saved
copy preserves the original bytes. A stop while saving a file can
leave a partial copy. The recovery record remains until the file and
directory have synced. Check the copy before removing any older one.

If the final reply is lost during the original review, sending stays
blocked. Copy unsaved edits before quitting and check the branch on
reopen. A failure before **private staging** can leave only the
on-screen text. At that point the terminal has yet to authorize the
branch. See the [session protocol](../recovery/README.md#terminal-retry-recovery)
and [store receipt](../store/README.md#terminal-retry-receipts).

### Check branch behavior and timing

The [tests](fork_test.py) compare ten branches against the
[Rust recording](reference/fork.out). The guarded terminal check also
runs the competing writer, interrupted exchange and offline delivery
cases. To measure locally after building, use a fresh directory.

```sh
work=$(mktemp -d "$TMPDIR/forks.XXXXXXXX")
ln -s "$PWD/kern/terminal/.build" "$work/.build"
bin/guard python3 -B kern/terminal/freeze.py "$work" --measure-forks
bin/guard python3 -B kern/terminal/fork_test.py "$work" --measure
bin/guard python3 -B kern/terminal/retry_test.py "$work" --measure
bin/guard python3 -B kern/terminal/files_test.py "$work" --measure
bin/guard python3 -B kern/terminal/picked_test.py "$work" --measure
```

The [file replay](files_test.py) compares six Rust retry manifests,
including the file contents and synthetic basenames. It checks all
four offline launch formats, stale data, interrupted confirmations,
permissions and cleanup. Its timer measures preview, confirmation and
target capture for a short draft with zero or one archived file. It
reports the minimum, median and maximum of seven samples in milliseconds
after two warmups. The zero-byte workload here means no attachment.

Use `--choices` in place of `--measure` with `files_test.py` to check
saved file selection, cancellation, restart, changed receipts and
offline delivery. `--choice-interruptions` isolates eleven abrupt exits
during selection changes. On reopen, only the published table counts.
A stop before rename may leave an owner-only `.picked-*` temporary file.
The terminal ignores it. The test covers process exits on a local
filesystem. It does not simulate a power failure.

Use a fresh directory per run. `--measure-choices` times omitting
and restoring a file with one other exclusion held
constant. It includes both private table replacements and the store
checks. It excludes screen rendering and delivery. The output gives the
table size and minimum, median and maximum time in milliseconds for nine
pairs after two warmups.

Use `--measure-additions` in place of `--measure` with
`files_test.py` and a fresh work directory. It times listing one
addition to a retry with ten archived files. It reports the minimum,
median and maximum of nine samples after two warmups. A separate
five-call pass measures peak new Python allocations per listing.
This excludes child memory, terminal frames, selection and delivery.

The [new attachment timer](picked_test.py) times adding one file by
relative path, reading back its review and removing the copy. It
includes the host, native commands and disk synchronization. It skips
keyboard input, repainting and provider work. It prints the minimum,
median and maximum milliseconds from nine samples after two warmups.
The zero-byte case here attaches an empty file.

The [retry timer](retry_test.py) measures first and second resends for
12-byte and 128 KiB edited prompts. The first creates the optional
receipt table. The second adds to the existing conversation layout.
It times preview and confirmation separately and excludes navigation.

The other two measurements regenerate the last reply in a six-message conversation
with one earlier edit. Each uses three warmups and ten timed samples.
Rust times the store call. The Slop terminal times the review and the
confirmation separately, including pipes and frame decoding. Confirmation
also saves the layout, reloads the transcript and checkpoints the private
draft. Neither timer includes human review, terminal painting or a provider.

## Project drafts

With `--edit` enabled, finish active sends and settle queued work first.
Press **Ctrl+B**, then **d** in the conversation, or choose **Project
drafts** from Ctrl+K. Check the project name and number at the top.
The list shows up to 16 drafts, newest first.

| Key | Action |
| --- | --- |
| Ctrl+S in the list | Review a text copy of the current private prompt for this project. The private draft and its attachments stay in place. |
| Up, Down, Home, End | Select a draft on this page. |
| PgDn | Show the next older page, when available. |
| Ctrl+R or PgUp | Reload the newest page. |
| Right | Read a full preview. Left or Esc returns to the list. |
| Enter | Insert the saved text at the caret or replace the selected range. The draft remains available. |
| Ctrl+E | Open a separate editor. Use Ctrl+J for a new line and Ctrl+S to review the replacement. |
| Ctrl+P in that editor | Review a separate copy, including when another window has changed the original. |
| Ctrl+W in that editor | Keep the changed text privately and return to the conversation. Ctrl+B then d resumes it. |
| Ctrl+D | Review removal of the selected version. |
| Ctrl+Z | Undo the last edit or removal within ten minutes. |
| Ctrl+F in the list | Forget that project's local undo copy. |

Save, edit, remove, Undo and Forget require a separate Enter on the
last review page. PgDn scrolls and End reaches the bottom. Esc cancels.
The review escapes control characters and non-ASCII text. The store
retains the exact UTF-8. Saving identical text again leaves one live
copy. An uncertain save keeps the private prompt. Check Ctrl+R before
trying again. In the separate editor, Esc and Ctrl+Q ask before
discarding changes. Ctrl+W leaves the edit on disk for later.

Ctrl+S in the **conversation** keeps its usual send behavior when
delivery is enabled. The project list never sends, attaches files or
adds to [sent prompts](#reuse-a-saved-prompt). The private prompt and
the project copy have separate lifetimes. A saved copy may reach other
devices through an approved [draft exchange](../sync/README.md).
After exchange, reload to see parallel edits. Editing or removing
one version keeps its siblings. A new edit or removal replaces the
previous Undo for that project.

### Resume a private edit

Reopen the same private directory, workspace and terminal slot. If
needed, use `--slot N` with the number shown in the original window.
Open the same conversation and press **Ctrl+B** then **d**. A pending
edit opens directly with its selection restored, even if the original
draft moved off the first page. Review the text again before saving.
A pending confirmation never carries across a restart.

* Ctrl+S checks the original draft ID, sequence and exact bytes. If
  another writer removed or replaced it, Ctrl+P offers to save the
  local version as a separate project draft.
* If a save was interrupted, check the shared list in another slot
  before publishing again. An interrupted confirmation can leave
  a private edit after the shared version has already changed.
* The recovery file disappears after a confirmed save, confirmed
  discard or an edit that returns the text to its original bytes.
  If the private file changes outside this window, the terminal
  refuses to overwrite it. The conflicting file stays on disk.

The [terminal worker](shelf_session.kn) keeps
`WORKSPACE.terminal.SLOT.project.PROJECT.THREAD.ktb` under the
private directory. This owner-only file is **unencrypted**. It
never enters the shared store, catalog or exchange. The project and
conversation must still be available. Deleted conversations may leave
a file for manual recovery.

### How the private file changes

The worker checks the exact previous bytes under the slot lock.
It finishes each sync before showing the changed text or selection.
Keystrokes that never reached the worker can be lost. Full snapshots
use a temporary file, file sync, rename and directory sync. Reopening
cleans up the abandoned temporary file for this edit.

* An active file begins with `KTL1`. Its first transaction contains
  one `edit` row with the original and current text, their byte split,
  the selection, and the workspace, slot, project, conversation, parent,
  draft ID and revision that identify this edit.
* Each small change appends a `splice` row. It records the step number,
  previous payload checksum, start byte, removed length, selection
  anchor and caret, and inserted UTF-8 text. Selection moves carry no
  inserted text. Each append uses the existing file and syncs it.
* The file can retain superseded private text while editing. A fresh
  snapshot replaces it after 128 changes, when either side of a
  replacement exceeds 4,096 bytes, or when the estimated overhead
  would exceed 16 KiB. Several replacements in one input packet
  also produce a single new snapshot.
* On restart the worker replays complete records. An incomplete last
  append stays on disk until the next change, park or removal. A bad
  checksum in a complete record, an invalid selection or an unexpected
  version stops recovery. Preserve the original file for inspection.
* Ctrl+W replaces the active log with a single `KTB1` row, dropping
  intermediate edits. This also lets the previous terminal at
  `72740ef` resume the file. That version refuses an active log.
  The current terminal reads either format and leaves the previous
  snapshot intact until you change or discard it.

### Check project drafts

The [project tests](shelf_test.py), [recovery tests](shelf_recovery_test.py)
and [log tests](shelf_log_test.py) use disposable workspaces. Run
these commands after [building](#p3-code-terminal).

```sh
work=$(mktemp -d "${TMPDIR:-/var/tmp}/project-drafts.XXXXXXXX")
ln -s "$PWD/kern/terminal/.build" "$work/.build"
bin/guard python3 -B kern/sync/build.py "$work/sync"
bin/guard python3 -B kern/terminal/shelf_test.py "$work" --sync "$work/sync"
bin/guard python3 -B kern/terminal/shelf_recovery_test.py "$work"
bin/guard python3 -B kern/terminal/shelf_log_test.py "$work"
```

To check how both clients handle stale edits, run the
[desktop and terminal replay](shelf_desktop_test.py) with the same
work directory. It uses the native desktop catalog offscreen and
two local stores. No display or provider is needed.

```sh
bin/guard python3 -B kern/desktop/build.py
bin/guard kern/watch/build.sh "$PWD/kern/desktop/build"
bin/guard python3 -B kern/terminal/shelf_desktop_test.py "$work" "$work/sync"
```

The sync executable is a test dependency only. For timing, use a new
directory with the same `.build` link. Pass `--measure` in place of
`--sync "$work/sync"` to time reload and selection. Pass `--measure`
to `shelf_recovery_test.py` to time insertion and Backspace with
private recovery enabled. The timers report median
milliseconds across 15 samples after two warmups at 96 columns by 24
rows. Measurements include the private session, the native helper on
reload, frame transport and decoding. They exclude a terminal emulator.

### Compare edit latency

The [comparison](shelf_bench.py) uses the published Slop compiler,
its Python forms package and the same tests against two disposable
builds. The following commands keep your checkout and installed
executables unchanged. Use a private directory on disk as `TMPDIR`.

```sh
source kern/env.sh
export TMPDIR=/var/tmp
work=$(mktemp -d "$TMPDIR/project-timing.XXXXXXXX")
mkdir "$work/previous"
bin/guard git archive 72740ef | tar -x -C "$work/previous"
bin/guard python3 -B "$work/previous/kern/terminal/build.py" "$work/base/terminal"
bin/guard python3 -B kern/terminal/build.py "$work/current/terminal"
mkdir "$work/replay"
ln -s "$work/current" "$work/replay/.build"
bin/guard python3 -B kern/terminal/shelf_log_test.py "$work/replay" "$work/base/terminal"
bin/guard python3 -B kern/terminal/shelf_bench.py --run "$work/base" "$work/current" > "$work/results.kn"
python3 -B kern/terminal/shelf_bench.py --read "$work/results.kn"
python3 -B kern/terminal/shelf_bench.py --read docs/terminal-edit-timings.kn
python3 -B kern/terminal/shelf_bench.py --read docs/terminal-edit-repeat.kn
```

Each build runs eight times, with four runs first and four second.
`insert` and `backspace` are the short test above. A separate test
alternates one Backspace and one insertion 64 times. It measures the
median and 95th percentile of all 128 inputs, then times the next
Backspace, when the log rolls over. It restores the file from input
128 to time reopening it in a fresh terminal process after startup.
The reader reports the median of the eight runs in milliseconds.
`written` counts serialized bytes for those first 128 inputs, before
filesystem overhead and excluding the initial snapshot. The
[first run](../../docs/terminal-edit-timings.kn) and
[repeat](../../docs/terminal-edit-repeat.kn) store the sum of the two
middle nanosecond values to preserve half-nanosecond medians.

## Reuse a saved prompt

In an idle editor, press **Ctrl+P** or choose **Saved prompts** from
Ctrl+K. The title shows the destination thread. Type or paste a substring
to search all submitted prompts and saved user revisions in this local
workspace. The list shows up to 500 matches, newest first. A narrower
query can reach older entries. Latin A through Z ignore case. Other
letters, spaces, percent signs and underscores match literally. The
filter accepts 512 UTF-8 bytes. Ctrl+U clears it and Ctrl+R reloads
the current catalog. The viewer leaves the catalog closed.

Use Up and Down to select, PgUp and PgDn to page, Home and End to
jump. Right opens a wrapped preview. The same keys scroll it. Left or
Esc returns to the list. Esc from the list cancels. Browsing leaves
each draft and selection intact. Resize to at least 32 columns and
seven rows to use the list. Control characters appear as replacement
symbols. Line breaks become spaces in the list and start new lines
in the preview. Font widths follow the terminal's existing estimates.

Press **Enter** separately to append the exact saved text to the end
of the current draft. Existing text, including a selection, stays in
place. No separator is added. The caret moves to the end. If the result
would exceed 128 KiB the draft stays unchanged. The terminal checks
the prompt ID and body again before saving. If either has changed,
press Ctrl+R to review the latest results. A lost save acknowledgement
pauses editing. Reopen the same private slot to inspect the saved draft
before trying again.

Reusing a prompt never sends it or changes its catalog position.
Private drafts, queued text and project drafts remain outside this
list. Finish active sends and settle queues first. Ctrl+P retains its
existing meaning during provider confirmation and Grok review.

The [catalog checks](catalog_test.py) compare the native results with
[the Rust store and terminal](reference.rs), including the 500-result
limit, message revisions and exact draft bytes. They exercise changed
selections, interrupted acknowledgement, pasted controls and two
disposable terminals. To time 50 and 5,000 prompts on the same machine,
run the following from the repository root after sourcing `kern/env.sh`.

```sh
bench=$(mktemp -d /var/tmp/p3-catalog.XXXXXXXX)
bin/guard python3 -B kern/terminal/freeze.py "$bench" --measure-catalog
diff -qr kern/terminal/reference "$bench/reference"
bin/guard python3 -B kern/terminal/build.py "$bench/.build/terminal"
bin/guard python3 -B kern/terminal/catalog_test.py "$bench" --measure
```

Both measurements discard three warmups and take the median of 20
samples on the same generated bodies. The Rust development build times
the store calls alone. The Slop measurement includes a 120 by 22 frame,
pipe traffic and Python decoding. Opening reloads the workspace. A
subsequent query searches its snapshot. These timings cannot establish
an end-to-end comparison between the two terminals.

### Reopening a catalog

The first open reads and validates the transaction log and prompts
table before the other workspace tables. Reopening, reloading or
appending can reuse those decoded rows. Under the shared workspace lock
the reader checks the workspace identity and compares the entire log
and table with the bytes it decoded, including both file ends. It reads
in 128 KiB blocks using the existing search buffer. No additional copy
of the catalog is retained. A difference in either file triggers full
validation and replay. A snapshot outside the catalog drops the cache.

Other tables still refresh on each open. Enter rechecks the selected
ID and body and keeps the lock until the private editor acknowledges
the save. Writers must follow the store locking protocol. A program
that edits files in place during a read can violate that protocol.

To compare first opens and reopens with the uncached terminal, use
the same compiler for both builds and an empty benchmark directory.

```sh
bench=$(mktemp -d /var/tmp/p3-reopens.XXXXXXXX)
mkdir "$bench/prior"
git archive 1a2b94b kern | tar -xf - -C "$bench/prior"
bin/guard python3 -B "$bench/prior/kern/terminal/build.py" "$bench/prior/.build/terminal"
bin/guard python3 -B kern/terminal/build.py "$bench/.build/terminal"
bin/guard python3 -B kern/terminal/catalog_test.py "$bench" --measure-reopens "$bench/prior/.build/terminal"
```

The two builds alternate order on each pair. Each fresh terminal opens
the same catalog twice and every rendered frame must agree. The
measurement includes the request, workspace reads and frame decoding.
It excludes startup, process shutdown and terminal painting. A first
open has no decoded catalog yet. The filesystem may already have the
bytes cached.

## Change providers

Open an editor with `--edit`. Press Ctrl+B then p, or choose **Providers**
from Ctrl+K. The first row names the current provider. Use the arrows,
Home, End, PgUp or PgDn to choose another enabled profile. Ctrl+R reloads
the choices. The panel needs 54 columns and 14 rows.

| What you see | What confirmation changes |
| --- | --- |
| Empty conversation | Switch the provider on this thread and clear its model and effort overrides. |
| Branch | Keep the original conversation. Copy the history, files and citations into a new branch and replace the focused pane. Keep a private copy of the draft and selection on both threads. |
| Pending handoff | Change the recipient on this branch. Choosing the sender again cancels the pending transfer. |

Read both counts on a branch. **Branch** includes the full local history
and files. **Next send** estimates the history for a text turn at the
time of review. The store uses up to 32 recent messages and 98,304 bytes,
skipping errors and shortening long messages. The byte count includes
each role label and line ending. It excludes the request headings and
your draft. No files are sent. Later edits can change this preview.

For Codex and Claude Code, h opens [Launch settings](#first-request-and-launch-settings)
on the selected command. A saved setting applies throughout this workspace,
even if you cancel the provider change. Esc returns to the list.

Press Enter to review the destination, then Ctrl+P separately to confirm.
Esc cancels. A paste or resize disarms confirmation. Changing providers
never sends a message. A **Save only** choice has no terminal launcher.
The terminal keeps the single trusted executable supplied with `--send`.
To send with a different supported preset, reopen with its name and
executable. Grok works on existing configured threads. The built-in
profile list omits Grok. This picker cannot sign in or create accounts.

The [native helper](provider_store.kn) uses the [same transaction](../accounts/selection.kn)
as the desktop. The [terminal](provider_io.kn) checks the workspace,
saved pane order, selection version, context revision, enabled choices
and proposed destination. It refuses to replace an existing private
draft on a new branch. Finish active sends and resolve pending queues
first. Other sessions using the same private directory must release
their delivery locks. If the choice goes stale, reload and review it.

The shared transaction and the new private draft checkpoint have
separate acknowledgements. If confirmation is lost, reopen and inspect
the saved panes before sending. The terminal blocks delivery and never
retries automatically. The original thread retains the last saved draft
even if the new branch has no private copy.

### Recover a draft after a handoff

Reopen the same private directory and terminal slot. On an empty
branch, **Draft on thread** identifies an available original. Open
**Providers** with Ctrl+B then p. Check the thread number and press
Ctrl+Y in the list to copy its saved text and selection into the empty
editor. Esc leaves it alone. No provider change, launch or send follows.
Outside the list, Ctrl+Y keeps its separate delivery recovery behavior.

This is a copy of the original thread's **current saved draft**.
The terminal checks the workspace, project, threads, handoff, sender, recipient,
last message and source revision again before copying. It leaves
newer typing intact. A later message, a return to the original provider,
a busy pane or a source draft over 128 KiB prevents recovery here.
Open the original conversation to inspect it separately.

Check **Slot** beside the thread number in Providers. Two windows can
share a conversation and keep different drafts. Each one copies only
from its own slot. A change to either conversation's provider selection
or history invalidates the open offer, even if someone restores the
previous provider or undoes an edit. Reopen Providers to review again.

If the saved editor revision changes under the slot lock, for example
when a backup is restored outside the app, the terminal pauses editing
and keeps the visible panes available for review. Use Tab to inspect
them, then Ctrl+Q and reopen the same slot. A same-revision rollback
cannot be distinguished by the revision check alone.

[Slop checks all candidate sources](../recovery/README.md#terminal-handoff-queries)
while restoring the opening panes. An offer gives the renderer a yes or
no answer. Opening the provider list rechecks that answer without
loading a parked draft into the terminal. An existing private row for
the destination protects it even if the row stores an empty string.
Only the explicit copy requests the original editor text. The terminal
holds a shared workspace lock during confirmation until the private
save returns. It releases the lock before waiting for another key.

When you clear the last character of a recognized handoff draft, the
terminal remembers that decision in this private slot. The suggestion
stays hidden after restart. You can still open the original thread or
type a new draft here. Sending, editing a queue or clearing another pane
does not dismiss this suggestion. Replacing text within the same input
batch counts as an edit if the result is nonempty.

The [private marker](../recovery/README.md#deliberate-clears-in-the-terminal)
is empty. Its filename contains local IDs. It can survive an interrupted
save even if the previous draft is still on disk. Earlier builds left
no marker, so you may still see offers for drafts cleared before this
change.

## Start a workspace or add a project

After building the terminal, choose a **new absolute path** for the
workspace data under an existing trusted parent. Keep that directory
and the private draft directory outside your project folders.

```sh
kern/terminal/.build/viewer --edit PRIVATE --new-workspace /absolute/path/to/new-store
```

Omit `--edit PRIVATE` to open the viewer after creation. Reopen the
workspace later with its ordinary STORE path. First launch does not
accept a provider executable. No account discovery or send runs.

In an existing editor press **Ctrl+B then n** or choose **New project**
from Ctrl+K. Leave at least one of the four panes free, finish queued
and active sends and use the same pane order as the saved workspace.
The new pane opens alongside existing drafts.

1. Type an absolute folder path. Ctrl+N begins another folder. You can
   also paste a list with one path per line. Choose up to 32 folders.
2. Tab switches between folders and the optional name. An omitted name
   uses the last component of the first supplied path. Backspace removes
   the last character. Ctrl+U clears the field.
3. Enter shows the resolved folders and the new idle Codex thread.
   The review escapes non-ASCII characters and control bytes. Use PgDn
   to read the remaining pages. Esc returns to editing. Esc in the
   editor cancels without creating anything.
4. Press Enter separately on the last page to create the project. A
   pasted Enter cannot confirm. If a root or the saved panes changed,
   review the new plan before trying again.

Use at least 56 columns and 9 rows. The [native protocol](../projects/README.md#terminal-project-plans)
supports names up to 128 UTF-8 bytes and existing folders with paths up
to 4,095 bytes each. No project directory is created, modified or scanned.
If the result is uncertain, quit with Ctrl+Q and reopen the workspace to
inspect it. A failed first publication can leave a reserved data directory.
Follow the [first workspace recovery notes](../projects/README.md#first-workspace)
and keep any files in place. Opening a multi-folder project does not
enable unsupported provider launches.

After building, run the [project checks](project_test.py) through
`bin/guard kern/terminal/check`. For a separate rendering check, install
the Slop cross compiler and `qemu-aarch64-static`, source `kern/env.sh`
and run `bin/guard python3 -B kern/terminal/project_cross.py`. The
[comparison](project_cross.py) feeds real plans to the Slop editor and
review screens on x86-64 and emulated ARM64. It checks every page
against the running terminal at 56, 79, 120 and 512 columns. The host
owns the filesystem and keyboard during this test.

## Opening an existing workspace

The terminal checks [workspace headers](../projects/README.md#native-commands)
before entering raw mode, allocating an identity or opening private
recovery. The standalone renderer also checks before creating a missing
lock, and again under the workspace lock each time it reads a snapshot.
A newer version stops the session with exit status 2 and a single message.
Use a compatible P3 Code build to open that workspace. Keep its files
and any existing private recovery data together.

This check covers KTL1 and the version, width, ordered names and
encoded types of 92 known KTB1 tables, including optional profiles,
assignments, retry receipts and delivery tickets. The [shared reader](../store/README.md#opening-an-existing-workspace)
refuses renamed, reordered or retyped columns before opening the viewer,
editor or delivery session. Empty and all-null columns carry no type.
A new table in the workspace namespace or an incompatible committed
change also stops startup. A change in meaning within one type may
go undetected. The terminal checks the locked log image once per
reload. A parked catalog can reuse its validated changes only after
both files match byte for byte. The reader validates rows and checksums
when loading a table. Close clients before migrating data.

The renderer checks [stored values](../store/README.md#checking-stored-values-before-use)
in the first locked snapshot before it acknowledges startup. A damaged
message role, stop state in a loaded turn, context measurement or pane
position can invalidate a snapshot even when a later log entry replaces
it. A failed initial read leaves the terminal in its normal mode and
does not allocate the editor identity or a private slot. The ordinary
workspace lock file can still be created. The header-only check remains
separate.

A viewer requests `--open-view` and waits for
`view` followed by LF. Both editor modes pass the worker path and
slot number and wait for 32 lowercase hexadecimal digits
followed by LF. The host waits up to 15 seconds for this reply before
enabling terminal modes. The separate `--check-format` command and
direct frame clients with explicit IDs still work. Rebuild the terminal
when updating the adapter.

[Launch measurements](../../docs/terminal-startup.md) include the
time to a visible edit, restored panes and a separate comparison of
first frames and reloads.

## Usage

Press **Ctrl+B then s** or choose **Usage** in Ctrl+K. This works in the
viewer and editor. Finish any active send first. The report includes the
workspace's saved replies, even for conversations outside the open panes.
It reads the local store without contacting providers. Ctrl+U keeps its
usual composer action.

| Key | Action |
| --- | --- |
| 1, 2, 3, 4 | Read the last 24 hours, 7 days, 30 days (default) or 90 days. Keep the current view. |
| Tab or Right, Left | Move forward or back through Overview, Providers, Timeline and Models. |
| Up, Down, PgUp, PgDn, Home, End | Move through rows or pages. |
| Ctrl+R | Refresh the current range. |
| Esc or Ctrl+C | Return to the same drafts, selections and undo histories. |

**Overview** shows processed tokens and reported dollars. Count uncached
input, cached input, cache writes and output once each. Reasoning is
already included in output. Default and Lean show average tokens on the
[first request](#first-request-and-launch-settings) with sample counts
in parentheses. These samples can differ from the number of replies.

Read the chart from oldest to newest. A dot marks an idle period, a
question mark means no token measurement and zero is a measured zero.
When columns run short, each cell shows the highest reading in its
interval. **Timeline** lists individual local periods newest first.
Its bars use the peak for the entire range, including rows offscreen.

**Providers** shows the share of all retained tokens and of reported
cost across pages. **Models** identifies the provider beside each model.
Both rank by processed tokens. An asterisk marks a partial figure.
Unknown costs and cache savings stay unknown. No prices are inferred.

The [shared reader](../statistics/README.md) samples the system clock
once per request for both frontends. It uses the machine's local
time zone and supports dates through 2037. It reads up to 262,144
matching usage rows. The terminal accepts up to 64 providers, 256 models
and 917,504 report bytes. It needs at least 40 columns and 8 rows.
At 112 columns the rankings fit one row per entry. If a refresh fails,
the last successful range remains visible with a warning. Retry with
Ctrl+R after checking the store and the `statistics` executable beside
`terminal`.

### Verify Usage

Run `bin/guard kern/terminal/check --rust` for the terminal comparisons.
The [Usage tests](usage_test.py) replay the frozen Rust reports, filter
control characters, reject incomplete snapshots and exercise Default
and Lean with a disposable Codex protocol fixture. Regenerate and check
the report references separately with `bin/guard kern/statistics/check --rust`.

With the Slop cross compiler and `qemu-aarch64-static` available, run
`bin/guard python3 -B kern/terminal/usage_cross.py` after building the
terminal. The [cross check](usage_cross.py) feeds the same reports to
the parser and renderer on both Linux targets. It compares every page
with the x86-64 terminal at 40, 111, 112 and 120 columns. Store access
and input dispatch stay on the host.

After the terminal build above, compare a warm terminal with the
desktop's detached Usage renderer on the same 30-day report.

```sh
source kern/env.sh
bin/guard python3 -B kern/desktop/build.py
bin/guard python3 -B kern/statistics/build.py kern/desktop/build/statistics
bin/guard python3 -B kern/terminal/measure_usage.py
```

[The measurement](measure_usage.py) alternates which frontend goes
first, discards four warmups and writes 32 paired samples in nanoseconds.
The test builds a temporary terminal with the same fixed report date as
the desktop before timing starts. Both start a fresh copy of the same
reader. The terminal processes keys
through a 120 by 22 frame and the desktop creates a new renderer and
reads its first tree. Timings include pipe transfer and decoding.
They exclude painting, shutdown and the outer application launch.
Refresh rereads the store. Switching to Providers reuses the snapshot.

## First request and launch settings

A muted line under a measured reply shows the token count of the first
model request and the mode that launched it. The value comes from
`reply_context`, including zero. A later usage report or settings change
leaves it alone. Missing measurements get no line. The store caps a
reported count at 100,000,000. Stopped and failed turns can have a
measurement too.

Press Ctrl+B then h while the pane is idle. The panel selects the last
visible measurement, or the newest one in that conversation if none is
visible. Left and Right step through measured replies across history
pages. Check the reply ID, excerpt and selected command. The command can
differ from the name on a profile. A hidden or unsupported provider has
no reply shortcut for changing its launch.

Choose **Launch settings** from Ctrl+K to start on Codex. In either
view, 1 selects Codex, 2 selects Claude Code and 3 returns to the reply
when one is available. Up and Down move between rows. Esc returns to the
pane. The viewer can inspect both settings. In an editor, press d for
**Harness default** or l for **P3 Code lean**. Read the command and new
mode, then press Enter separately to save. The choice applies to future
turns using that command in the workspace. It neither sends a prompt nor
enables execution for a custom profile. The panel needs 46 columns and
13 rows. Resizing or pasting cancels a pending confirmation.

The [reader](firsts.kn) loads the measurements, message versions and
settings under one shared lock. The [panel](launch.kn) releases the
lock before waiting for input. The [writer](launch_store.kn) runs inside
the terminal's existing `rewind` helper. It verifies the workspace and
prior choice under the exclusive write lock. A change made from the
reply row also requires the same thread, message version, token count,
original mode, enabled command and profile revision. A stale selection
or lost acknowledgement asks for Ctrl+R. Inspect the refreshed choice
before deciding whether to change it. The terminal never retries the
write on its own.

## Saved tools

Press Ctrl+B then t or choose **Saved tools** in Ctrl+K. Wait for any
active delivery to finish first. The view opens the newest reply with
tool calls for the focused conversation. Left and Right move between
those replies. Up, Down, PgUp, PgDn, Home and End scroll the calls.
Ctrl+R reloads the newest matching reply. Esc returns to the original
pane. Pasting or typing here leaves the editor and queue alone.

Use the prompt excerpt and reply ID to identify the turn. The count
shows how many calls remain visible out of the original total. Each
reply shows its latest 64 retained calls in order. The turn duration
and issue count refer to the full reply. Individual durations appear
only when measured, including zero. Older entries may lack a number
or a detail. An interrupted call can have no final duration.

[The panel](saved.kn) reads the transcript and activity from the same
locked snapshot, then releases the lock before browsing. Changes from
other windows appear on reload or reopening. Ambiguous reply links,
orphaned records and unfinished turns are excluded. The panel uses
the [same native reader](../store/store.kn) as `reply-tools`. It does
not write the store or require an executable to be configured.

## Attach files to a draft

1. In the editor press Ctrl+F. Type or paste a path. Relative
   paths start in the thread folder, or the first registered project
   folder when there is no override. Absolute paths work as well.
   Enter the path literally, without shell quotes or expansion.
2. Review the path. Press Enter separately to copy the file into
   private storage. Watch for **File attached**. Repeat to add files.
   Changing or deleting the original after this point leaves the
   selected bytes unchanged.
3. With an empty path, use Up and Down to select a copy. Ctrl+D,
   then Enter, removes that copy. Esc cancels removal. Ctrl+U clears
   the path. Esc returns to the editor. Clearing prompt text keeps the
   files until you remove them or the store accepts the send.
4. With delivery enabled, enter a prompt and press Ctrl+S. Check the
   provider, thread, text, names, types and byte counts. Press PgDn
   or End on long reviews. Enter on the last page starts a direct
   countdown or adds a [queued prompt](#files-on-queued-prompts),
   as shown in the footer. Esc cancels the review and keeps your files.

Use at least 56 columns by 9 rows. The review escapes controls and
non-ASCII characters. A pasted newline invalidates the path.
Ctrl+U lets you start over. Links, folders, devices and pipes are
refused. A selection can have 100 files. Each image must fit 10 MiB.
The private table and final turn transaction must each fit 16 MiB,
including metadata. A valid selection can exceed the final turn limit
when the prompt and ticket are included.

**Recovery.** Open the same private directory, slot and thread.
The [native file table](../send/picked.kn) and text checkpoint are
separate. The table has mode 0600 and contains the basenames, types,
bytes, source tokens and scope. Its name is
`WORKSPACE.terminal.SLOT.files.THREAD.ktb`. Source paths stay out of
the table and prompt history. The copies are local and unencrypted.
A forced exit can leave a temporary `.picked-*` file in the private
directory. Keep that directory private.

A confirmed acceptance removes the matching private image, even
when the provider later fails. A lost acknowledgement can leave the
copies. Ctrl+F flags already sent files and Ctrl+D lets you remove
each one. If the list cannot be read, preserve it and check its
permissions, workspace and slot before trying again. The terminal
never restores a countdown or sends a draft on reopen.

Selection stays on the original thread during a provider handoff.
The new thread needs its own files.
On an [archived retry](#retry-with-archived-files), Ctrl+F adds files
after the retained originals. Tab with an empty path opens the saved
file list. Review both groups before confirming.

The [replay](picked_test.py) uses disposable PTYs with the four
built-in provider formats. It compares the [Rust direct
send](reference/direct.out) after the original files have been
deleted. Run `bin/guard kern/terminal/check --rust` to regenerate
and compare the reference and exercise the terminal.

## Private editor

Each pane has a separate composer. Typing or pasting replaces the
selection. The bar shows the active caret and reverse video marks
selected text. The editor displays up to half the pane height, capped
at ten lines, and keeps the caret in view when the pane is resized.

| Key | Action in the editor |
| --- | --- |
| Left, Right | Move one extended grapheme or collapse to the corresponding end of a selection. |
| Up, Down | Move by a wrapped row using the current cell column. |
| Shift+arrows | Extend or reverse a selection. |
| Ctrl+Home, Ctrl+End | Move to the start or end of the whole draft. |
| Shift+Home, Shift+End | Select to the start or end of the draft. |
| Ctrl+A, Esc | Select all, or collapse to the caret. |
| Backspace, Delete | Remove the selection, previous grapheme or next grapheme. |
| Enter | Insert LF. Enter still chooses a row in a list. |
| Ctrl+U or Ctrl+C | Clear the focused draft text. With delivery enabled, Ctrl+C takes the Stop or pause action first. |
| Ctrl+B then u | Undo the last text change in this pane. |
| Ctrl+B then y | Redo it. A new change discards the redo steps. |
| Ctrl+W | Park the draft and close the pane. Reopen with Ctrl+O. |

Each open composer keeps up to 128 steps and 1 MiB of changed text in
memory. Typing can join an adjacent typing or deletion run. A paste,
newline or Reply gets its own step. Undo restores the previous text and
directed selection. As on the desktop, undoing Reply places the caret at
the start, and redoing it places the caret immediately after the quote.

These keys apply to the ordinary composer when its delivery and queue
are idle. Saved message revisions have [separate controls](#edit-a-saved-message).
Private recovery saves the current draft and selection. Closing the
pane, switching to a different thread or restarting drops its undo
history. Submitting a draft to the queue or releasing it for delivery
also clears those steps. Cancelling the countdown keeps them.

The ordinary composer and the temporary queue editor move and select
in logical text order. Backspace removes a whole grapheme. For example,
one press removes both the letter and its combining accent in `é`.
Delete works forwards. CRLF, flags and joined emoji stay together.
After a change that joins text across the caret, the caret advances
to the end of the resulting grapheme. This also applies when deleting
a separator joins its two neighbors. The editor preserves the exact
UTF-8 bytes without normalization or thread link expansion.

[clusters.kn](clusters.kn) calls Rune's shared grapheme scanner with
Unicode 18, the version in P3's locked `unicode-segmentation` 1.14.0.
The virama U+094D before U+0915 forms one grapheme under this pin.
Unicode 17 would put another caret stop between them. The scanner
receives the entire remaining slice of the current pane, with no
artificial boundary at byte 65,536. Each pane caches up to 131,072
four-byte ends in memory. Edits discard cached boundaries from the
splice onwards because joining and flag pairing can change.
Pane moves, draft replacement and swaps into or out of a queue edit
discard the corresponding index.

[editor.kn](editor.kn) wraps the full draft at grapheme boundaries and
keeps one row map for repeated vertical keys. It sums the Rust scalar
cell widths within a grapheme. A cluster too wide for the pane, over
256 bytes or larger than the row budget (16 bytes per pane column
plus 64) appears as a single ellipsis. This affects only display.
The terminal may shape a sequence more narrowly. Visual bidi movement
and exact emulator glyph measurements remain outside this editor.

The maximum is 131,072 bytes per editor after replacement. Bracketed
paste is buffered until the closing marker, even across reads. Its
contents never enter the shortcut decoder. Invalid UTF-8, NUL or an
oversized paste rejects the whole insertion. An incomplete paste is
discarded at EOF. CR, LF, tabs and escape bytes persist exactly. Only
LF starts a new display row. Paste in lists and in the viewer is ignored.
The terminal must supply trusted bracket markers. An unbracketed paste
looks like typing and the first literal closing marker ends the paste.

### Recovery contract

The build compiles the composed store, private recovery, durable send
controller, watcher, runner and receipt reducer. Both editor modes use
the renderer's locked opening snapshot. The renderer reuses the store's
[workspace identity](../store/README.md) checks and durable publication
code. The first editor takes an exclusive lock to create a missing
16-byte `sync-id`. Concurrent editors recheck its presence after
acquiring the lock. Subsequent opens use a shared lock.

The Slop renderer starts `session PRIVATE WORKSPACE terminal SLOT panes`
after reading the workspace ID under the lock. It owns the worker's
request and reply pipes in both editor modes. The worker tries the slot
without waiting. The renderer allows five seconds for a reservation,
checks the requested slot and stops the worker on a malformed or late
reply. A pending retry keeps the workspace lock through
[reconciliation](#recover-an-interrupted-retry).

The renderer closes the request pipe and waits for the worker at exit.
Tests can still supply a pair of descriptors to exercise lost replies.
The native supervisor checks the private path and manages the terminal.
For delivery, [relay.kn](relay.kn) connects the renderer to the same
durable controller, target query and watcher as the Python adapter.
The controller checks the acceptance proof and final turn identity.
If a launch is uncertain, use Ctrl+Y to check the ticket before retrying.

[private.kn](private.kn) reads the native [session protocol](../recovery/README.md#window-api)
directly. The directory is owner-only (0700), and the session's lock
and KTB1 file are private (0600). Terminal and desktop slots are separate.

The native task verifies the workspace ID under the store lock on each
snapshot. At startup it [opens all panes together](../recovery/README.md#opening-all-panes-together)
using one private snapshot read. Later panes use `get`. Project, thread and
parent must match. A changed pane position is allowed. A refresh with
a vanished thread or changed identity fails closed. A corrupt session
or oversized recovered editor stops startup without rewriting the file.

The editor tests compare the first rendered frames from the original
handshake and the single-read handshake. To measure both on Linux after
building, run the following from the P3 root. Use a fresh temporary
directory for each run.

```sh
source kern/env.sh
work=$(mktemp -d /var/tmp/p3-open.XXXXXXXX)
ln -s "$PWD/kern/terminal/.build" "$work/.build"
bin/guard python3 -B kern/terminal/editor_test.py "$work" --measure-opens
```

The measurement alternates the two protocols over three warmup pairs
and 20 timed pairs per case. It includes starting the private session
and terminal task and receiving the complete first frame. It excludes
PTY setup, terminal emulator painting and shutdown. Process read counts
include pipe input and runtime overhead.

The session stores anchor and caret as UTF-8 byte offsets. For older
scalar positions inside a grapheme, a collapsed caret moves to its end.
A selection expands outwards, preserving its direction. Opening alone
does not rewrite a session. The next checkpoint saves the adjusted
offsets with the other open drafts.

A dirty input packet triggers a synchronous revision-checked
`checkpoint` of all open panes before the next frame. Closing, reloading
or entering a list flushes earlier edits in that packet first. Empty
drafts clear their own keys. All other parked threads survive. This
trades Rust's save delay for a clear acknowledgement boundary. After
interruption the last acknowledged edit is durable. A write still in
flight may also have landed. A stale revision, capacity failure or lost
acknowledgement pauses editing with the local text visible. Tab reviews
panes and Ctrl+Q leaves without retrying. Unsaved changes can be lost
on exit. There is no automatic merge or second writer takeover.

The session limit is 68 editors and 16 MiB including encoding. Local
focus, scroll, zoom and pane order are transient. Editing alone never
publishes project drafts, changes transcripts or submits prompts.

## Registered Codex profiles

To send from existing top-level threads with registered Codex profiles,
supply one explicit mapping per thread. For example, replace the sample
names, thread numbers, executable, version numbers and homes below.

```sh
kern/terminal/.build/viewer --edit PRIVATE --slot 2 \
  --codex 61 "Work=/absolute/path/to/codex" 3 /absolute/work/home \
  --codex 62 "Review=/absolute/path/to/codex" 5 /absolute/review/home \
  STORE 61 62
```

This starts trusted executables when you submit text. A real Codex
installation can contact the provider, use your account and change files.
Keep private drafts and homes in separate directories. Up to four
distinct thread IDs and four distinct profile names can be mapped.
The executable must be an absolute path. Each name must fit 16 UTF-8
bytes. The registered name, version, stock arguments and canonical
home have to match. No program is inferred from the store.

Streaming is enabled for these mappings. Attachments, child threads
and thread overrides are unsupported. The viewer keeps the existing
controls below. Send with Ctrl+S and stop a running turn with Ctrl+G
when its queue is empty.

## Opt-in text turns

`--send` requires `--edit` and one exact profile name, `Claude`, `Codex`,
`Grok` or `OpenCode`, followed by an absolute file with execute permission.
The executable must be trusted. There is no PATH lookup or fallback.
Only existing top-level threads with that profile and settings supported
by the [bound watcher](../watch/README.md#bound-releases) can send.
The executable runs in the project with the watcher's normal permissions
and a provider deadline of 60 seconds. A real program could change
files or use the network. Tests use disposable projects and synthetic
children. Use the check below to reproduce them.

| Key | Action with delivery enabled |
| --- | --- |
| Ctrl+S | Review any attached files first, then start a three-second countdown. During a direct hold a repeated press has no effect. During a turn or with a queue it adds a follow-up. |
| Ctrl+G | With no queue, undo a direct hold or request Stop from a watcher. With a queue, pause or resume it. |
| Ctrl+C | Stop the active watcher and pause its queue. With only a timer, cancel a direct hold or pause a queued one. |
| Ctrl+Y | Check an unconfirmed ticket with the store. Never launch it. |
| Enter | Insert a newline. |
| Tab or Ctrl+B then a number | Move focus while another pane counts down or runs. |
| Ctrl+Q | Exit, cancelling holds and requesting Stop on open watchers. |

Each header shows its own countdown and outcome. Editing a direct hold
or starting a paste cancels its countdown. The held text stays in
the composer. A released turn frees the composer for new typing, which
is checkpointed independently. The last saved session slot and thread
identify the recovery to reopen. Completion refreshes the snapshot while
keeping the user's scroll position and focus. An older history page
stays open until End. Opening lists and closing panes wait while any
turn is held or running. Switching, zoom, split resizing and history
navigation remain available.

[delivery.kn](delivery.kn) drives the existing [native send
controller](../send/README.md#bound-watcher) with client `terminal`
and the private session's slot. [The relay](relay.kn) supplies
monotonic time, typed events and
bounded pipes to the terminal build's controller, store and watcher.
The controller owns the timer, token, thread claim and durable ticket.
The store owns acceptance. A target query can initialize the store's
ticket table. Sealed absence records the decision without prompt text.
The terminal shows stored replies through its normal control filter.
Raw provider output never reaches the PTY.

1. Checkpoint the editor and bind by thread. Resolve the configured
   target and intern the full route and predecessor. The controller's
   local commands (`/brain` and `/github`),
   blank drafts and unsupported targets stay in the editor. Other text
   uses the normal prompt path. There is no organizer flag.
2. At the deadline checkpoint the editor while the held text is still
   durable. Clear it only for a direct hold. Resolve the target again.
   A mismatch or competing claim restores a direct draft or pauses a
   queued item. Only a fresh `released` result permits `dispatch`.
   Pass that one packet intact to the bound watcher. The store checks the
   route and predecessor again inside its acceptance transaction.
3. On `started`, compare the watcher's turn ID with the store's
   `send-resolve` reply and pass its 160 bytes to `settle`. Follow
   the watcher until its matching final row or an interruption. Stop
   is a request. An accepted user turn stays in history even if stopped.
4. Reopen the same slot and thread after interruption. A held draft
   never auto-arms. A released ticket stays unconfirmed until Ctrl+Y.
   This probe can permanently seal absence. A sealed absence restores
   the unsent draft. Proof of acceptance consumes the ticket without
   restoring or resending the prompt. Missing evidence leaves it
   unconfirmed. The terminal also reports an interruption if settlement
   succeeds without a live completion callback. Check the history and
   reload with Ctrl+R. An accepted turn whose watcher disappeared can require
   separate store recovery after its thread lock clears.

If a durable draft differs from the private editor, both copies survive.
The controller parks ordinary recovered text at the head of the paused
queue without a target. Withdraw it to an empty composer to review it.
If the queue has no recovery space or the text cannot be queued, sending
stays blocked. Save the newer text elsewhere before clearing the editor
and reopening the slot to recover the other copy. There is no automatic
merge, retry or watcher reattachment. Each private send slot can bind up
to four threads, including closed panes with pending work.

Attachments, account selection and project creation remain outside
this terminal. Only Grok has an opt-in permission review.

### Offline OpenCode

Use an explicit synthetic executable and a disposable one-folder
workspace. For example, the [offline peer](../provider/opencode_fixture.py)
accepts the prompt `usage "π"` followed by a newline in an empty
OpenCode thread. Enter inserts that newline and Ctrl+S starts the timer.

```text
kern/terminal/.build/viewer --edit PRIVATE --slot 3 --send OpenCode /absolute/path/to/opencode_fixture.py --preview STORE THREAD
```

Omit `--preview` to show only the saved response. The terminal uses
`send-target THREAD OpenCode` and the existing bound watcher. The
[stock preset](../watch/README.md#opencode-adapter) requires one
registered folder with matching identity, command `opencode` and sole
preset argument `run`. It disallows custom profile metadata, thread
folder overrides, model, effort, tier and lean mode.
The child receives `run --format json` with history and prompt on stdin.
A reviewed file send adds one `--file PATH` per attachment before `--format`.
An executable path is a separate trust decision outside the saved
route. The terminal does not sandbox the program or block its network
access. Only offline synthetic executables have been tested.

Tool events cannot request an answer here. `--review-grok` is rejected
for OpenCode. Stop discards the transient preview. The saved receipt
decides the final status, including errors after provisional output.
The store records cumulative `opencode` usage when reported, without
inventing first-request context. The terminal displays the saved
message and status. It has no separate token or cost display.

[The launcher](viewer.kn) accepts the four explicit names above.
Without `--send` the viewer and editor leave delivery disabled.

### Grok permission review

Grok denies permission requests by default. Enable review only with
a trusted executable. Allowing a request can let it act on your files.

```text
kern/terminal/.build/viewer --edit PRIVATE --send Grok /absolute/executable --review-grok STORE THREAD
```

For assistant previews too, put `--preview` before `--review-grok`.
The flag is specific to Grok and applies to direct turns and queued
follow-ups launched in this process. Each request expires within the
remaining 60-second turn deadline. There is no extension while reading.

A pending request shows **^P Review** on its pane. It never opens itself
or takes focus. Switch to that pane before opening it. The composer and
any queued edit stay in place behind the review.

| Key | In the review |
| --- | --- |
| Ctrl+P | Open the current request from its pane. |
| Up, Down, PgUp, PgDn, Home | Read the complete request. PgDn advances at most one displayed page per input batch. |
| Ctrl+D | Deny this request. The provider may continue. |
| Ctrl+L, then Ctrl+T | On the last page select **Allow once**, then wait for **Confirm allow once** before confirming. |
| Esc | Dismiss without answering. Reopen while the same request is pending. |
| Tab | Dismiss and switch panes. A temporary queue editor retains focus. |
| Ctrl+C | Cancel the turn and discard a pending choice. |
| Ctrl+Q | Exit and request Stop. |

[review.kn](review.kn) shows the original pane number, thread ID and
remaining seconds separately from the untrusted description. At least
52 columns and seven rows are required to answer. Resizing resets the
view and cancels confirmation. Each logical line starts with `|`, with
`+` for a wrapped continuation. Backslashes double and non-ASCII or
control characters appear as `\u{hex}`. LF starts a new line. This
reversible display preserves every byte of the valid UTF-8 description,
including trailing spaces, without executing terminal escapes. The
bound reader accepts at most 8,192 description bytes. There is no
truncated approval path or persistent permission choice.

Each action requires a separate raw key record. A quiet input poll
separates selection from confirmation. A second quiet poll after
confirmation lets Stop or other input revoke the pending allow before
the write. The poll interval is 150 ms. Enter, Y, N, Alt+Y, Alt+N,
bracketed paste, provider text and preview frames cannot answer. As
with the editor, use a trusted terminal with bracketed paste. A PTY
cannot distinguish a program injecting timed raw keystrokes from
someone pressing those keys.

Before answering, Slop polls again and checks the active turn, prompt
and delivery ticket against a fresh locked snapshot. A changed offer
dismisses the review, even if its description is identical. The host
checks the original watcher, pane position, controller slot, thread,
token, turn and exact request object. The [bound review channel](../watch/README.md#bound-grok-review)
checks the ticket and monotonic deadline again. **Decision sent** reports
one pipe write. The saved reply or error remains authoritative. Failed
writes are never retried. Closing the terminal cannot recall a choice
already written. Permission tickets, descriptions and choices stay out
of drafts, queues, session files and the delivery ledger. Nothing
reopens or replays an unanswered request on restart.

### Live assistant text and tool calls

Add `--preview` immediately after the executable to display provisional
assistant text and tool calls for direct turns and queued follow-ups.
Each call appears in arrival order with the same short status as the
Rust terminal. A tool can appear before the first word of an answer.
Running and final statuses are separate lines. Arguments, result bodies
and raw identifiers stay out of these lines.
Leaving it out keeps ordinary bound delivery. Viewer and editor-only
invocations reject the flag. Each launch requests a fresh channel.
A fast turn may go straight to its saved result.

The adapter uses the [bound activity pipe](../watch/README.md#live-tool-activity).
It reads only after the watcher, store proof and native controller agree
on acceptance. The existing nonblocking reader consumes up to 16 KiB
once per waiting poll. The producer can drop the stream when the pipe
fills. The source can emit 65,536 assistant bytes across 512 records,
plus two events per call for up to 4,096 calls. The adapter forwards
up to 512 KiB of complete tool records. Further tool records can drop
while text continues. The combined terminal preview retains the first
65,536 bytes, stopping before a split scalar or tool line. There is no
acknowledgement or retry for previews. A missing, closed or malformed
channel leaves the delivery result on its independent receipt path.

[live.kn](live.kn) binds the prefix to the current thread, job token,
query digest and turn. On the first prefix and every subsequent snapshot,
it checks the live turn and ticket against the workspace, client, slot,
provider and latest user message under the same shared lock as history.
Losing the binding drops the prefix for the rest of that job. The
additional tables share the reader's memory and validation limits.
An invalid store image still fails closed.

On the latest page, [history.kn](history.kn) displays the accepted
prompt once as `You`, followed by the provider and its growing text.
The same control filter, cell widths and byte anchors apply to ordinary
history and previews. PgUp holds the passage through growth and resize.
End follows the tail again. Older pages omit previews. A prefix that
would exceed the formatted page budget is omitted. Reasoning and permission
events remain separate. The watcher can save measured call durations
even if the reader drops events. A launch without an activity pipe
retains the untimed receipt format.

Stop, failure, loss of the reader, completion and exit discard live text.
The saved transcript supplies the final reply or error, even when it
differs from the last prefix. Previews never enter the ordinary draft,
temporary queue edit, private checkpoint, queue, ticket or store. Reopening
a window cannot replay them or attach to a previous watcher.

### Files on queued prompts

Wait for **Accepted** before attaching files while a provider is running.
Press Ctrl+F to add copies to the next draft. Press Ctrl+S and check the
thread, text, filenames and sizes. On the last page, **Enter queue with
files** adds this follow-up. If the earlier turn finishes and leaves the
queue empty while you are reviewing, press Ctrl+S again to review a
direct send. An old confirmation cannot start a different kind of send.

A label such as `Paused 1/2  +2 files` refers to that queue entry.
Press **Ctrl+B, then q** to pause and inspect it without withdrawing.
The review opens on the saved filenames, types and byte counts. Tab
switches between the files and the full prompt. A text-only item opens
on the prompt. Use Left and Right for adjacent entries, Up and Down to
scroll, PgUp and PgDn for pages, and Home and End for the edges.
Esc returns to the same draft and selection. Ctrl+G resumes separately.

Review needs 44 columns and eight rows. Filenames and prompts escape
controls and non-ASCII characters. If the saved private copy is missing
or has changed, its list stays hidden. Tab still shows the prompt.
Ctrl+R checks the selected entry again. Viewing it cannot authorize
delivery. The store validates the files again before release.

Ctrl+O edits its text and Ctrl+Up or Ctrl+Down moves the whole entry.
To change the files, withdraw with Esc into an empty composer and use
Ctrl+F. Already selected draft files count as an occupied composer
even if the text is empty. Opening the file picker during a follow-up
countdown pauses the queue. Resume explicitly with Ctrl+G.

Each set has a private, unencrypted copy named
`WORKSPACE.terminal.SLOT.queued.THREAD.DIGEST.ktb`. Keep it alongside
the [send checkpoint](../send/README.md#terminal-file-bindings).
A changed or missing copy blocks dispatch. Restore the exact copy from
a trusted backup before resuming or withdrawing. If the terminal closes
during transfer, reopen the same private directory, slot and conversation
with delivery configured. The durable queue decides which identical
copy to keep. A newer draft remains separate. The [Slop store](../watch/README.md#transfer-queued-files)
moves the files and [stages the reviewed copy](../watch/README.md#stage-a-reviewed-selection)
for the watcher. The adapter receives only metadata. A late confirmation
for a direct send leaves a changed selection intact.

After an interruption between acceptance and cleanup, reopen the same
thread with delivery configured. While the adapter holds the slot lock, the
Slop store checks leftover queue copies against the [saved turn](../watch/README.md#interrupted-queue-cleanup).
It keeps unconfirmed work, files referenced by the queue, changed copies
and copies without complete evidence. Recovery checks at most eight
candidates among the first 4,096 entries in the private directory per
thread. It budgets 250 ms for lookup and verification. Filesystem calls
can take longer. Skipped copies may remain until a later open.

Use `--measure-review` in place of `--measure` below to time startup,
opening the review and switching to the prompt. The timer includes
Slop rendering and the local pipes. It stops before emulator paint.

Use `--measure-transfer-memory` to trace Python peak bytes during
enqueue and withdrawal for 4 KiB and 10 MiB attachments. It reports
five samples per operation after one warmup and excludes the child
processes and restart between operations.

Use `--measure-review-memory` for the minimum, median and maximum peak
bytes allocated by the Python reference adapter across five reviews after one warmup.
This covers the legacy descriptor reader used by older renderers.
Current renderers retrieve [file metadata](../watch/README.md#review-queued-files) directly.
It excludes the Slop child, the terminal frame, queue setup and existing
allocations. Use a fresh work directory for each run.

The [tests](queued_files_test.py) replay [six Rust queue states](reference/queued-files.out),
then check offline delivery, changed bytes, interruptions, stale reviews
and malformed records. To time a local build with one queued attachment,
one paused text entry and no provider, use a fresh directory.

```sh
work=$(mktemp -d "$TMPDIR/queue-files.XXXXXXXX")
ln -s "$PWD/kern/terminal/.build" "$work/.build"
bin/guard python3 -B kern/terminal/queued_files_test.py "$work" --measure
```

The timer prints minimum, median and maximum milliseconds across nine
samples after two warmups. Enqueue and withdrawal include private disk
writes. Reopen starts a new controller and reads the paused queue.
It defers file access until the files are needed. The timer excludes
initial file selection, keyboard input, painting and provider work.

### Queued follow-ups

Use Ctrl+S with a new draft while a watcher is starting or running, or
while the pane already has a queue. Up to eight prompts fit per thread.
The controller reserves a ninth position for interrupted recovery. Full
queues and rejected submissions keep the draft and its selection. A
single preview above the composer shows the state, selected position,
count, attachment count when present and clipped text. The first item
is next regardless of selection.

| Key with a queue | Effect |
| --- | --- |
| Ctrl+B then q | Pause and inspect the full prompt and its files. Esc leaves the queue paused. |
| Ctrl+G | Pause or resume. Resuming while idle starts a fresh countdown. |
| Up, Down | Review the previous or next item. A queued countdown pauses on review. |
| Ctrl+Up, Ctrl+Down | Move the selected item earlier or later. |
| Esc | Withdraw the selection and its files to an empty composer. If occupied, pause and keep both drafts. |
| Ctrl+O | Pause and edit the selected item. Ctrl+S commits, Esc cancels. Both leave the queue paused. |
| Ctrl+U | Clear the ordinary draft or the temporary editing text. |

[queue.kn](queue.kn) follows [Rust's terminal outbox](../../src/tui/outbox.rs).
The opt-in key for adding text remains Ctrl+S so Enter always inserts
a newline in a composer. While reviewing a queue, Ctrl+K still offers
the conversation list when idle. Shift+arrows remain available for
composer selections. During launch, wait for acceptance before opening
a queue edit. The temporary editor holds focus until it closes. It keeps
the ordinary draft and both selection offsets in private recovery.
An interrupted amendment loses only uncommitted changes.
The original queue item remains durable until a version-checked save.
Edits keep the original destination and predecessor.

The first item added during an active turn runs after successful
completion unless paused. A queued timer leaves the ordinary composer
free for typing. Editing, pausing or withdrawing the queued item revokes
its timer. The controller checks the original route and predecessor again
on release. A changed destination, failure, Stop or a hidden pane at the
deadline prevents automatic continuation. The store commits one ticket
per release. Only a matching acceptance advances sibling predecessors.

Queues always reopen paused. Reopen the same slot and thread, inspect
the preview and use Ctrl+G to resume. If a ticket is unconfirmed, use
Ctrl+Y first. Even successful reconciliation requires an explicit resume.
Opening a different slot does not move a queue. Changing a paused item's
text cannot retarget it. Withdraw it and review the destination before a
fresh submission. No command silently discards a queued item.

## Native view

[build.py](build.py) composes the native Slop table and log readers with
checked sections of the store and core sources. It checks insertion
points, omits the unused write offsets and retains the shared lock
descriptor until the snapshot is ready. No shared source is edited.
In viewer mode the store reader can create an empty `lock` file.
All workspace KTB1 and KTL1 images stay untouched.

[view.kn](view.kn) checks layouts and replays the log once per snapshot.
It indexes interleaved messages and file metadata by native keys. The
shared lock is released before the input loop resumes. Ctrl+O and the
Conversations command refresh the snapshot, as does Ctrl+R. A vanished
open thread or invalid snapshot stops the reader. The host restores the
terminal on that error.

[history.kn](history.kn) takes up to 128 messages and 2 MiB of bodies
strictly below the prior page's oldest message ID. It keeps 256 return
cursors per pane. Following the end and reading from a fixed UTF-8
byte anchor are distinct states. Attachments display escaped names and
byte counts, never contents. [screen.kn](screen.kn) switches to two
columns at 100 cells, spans the last odd pane across the grid and
temporarily shows only the active pane if the grid is too short. The
viewer footer shows each pane number and thread title. Edit mode uses
that area for the composer. The focused pane has an accent and bold header.

[text.kn](text.kn) uses scalar advances frozen from unicode-width 0.2.3.
Rust character widths can differ from an emulator's grapheme shaping.
C0, DEL and C1 controls are filtered. Only LF creates a
line break. The viewer also removes directional formatting controls,
Unicode line and paragraph separators and BOM. Variable text never
writes a terminal escape. [keys.kn](keys.kn) owns key sequences, UTF-8
search, navigation, bounded split changes and bracketed paste handling.

The viewer caps the display at 512 columns by 256 rows. The Rust minimum
is 8 by 4 cells for panes and 10 by 5 for a list. Up to 4,096 recent
threads plus open panes participate in search. Search accepts 512 UTF-8
bytes and uses Slop's Unicode lowercase tables per scalar. Contextual
case rules and long query scrolling remain open. The picker filter and
transcript still use scalar boundaries. Each table has at most 1,048,576
index slots, subject to the native codec's shared 160 MiB arena and cell budgets. A formatted page
must fit 4 MiB. Rows with extreme zero-width runs are clipped after a
bounded byte budget. Invalid IDs, malformed data and oversized pages
fail closed.

## Host boundary

[viewer.kn](viewer.kn) supervises read-only sessions, offline editing,
text and file delivery, and initial workspace creation. It handles HUP, INT, QUIT, TERM and TSTP through a signal
descriptor. If the renderer dies, the supervisor restores the terminal
before reporting the failure. An uncatchable kill of the supervisor
itself can still require a manual terminal reset.

The launcher checks that input and output use the same terminal.
It saves and restores termios, the alternate screen, bracketed paste
mode and cursor visibility. It passes duplicate input
and output descriptors to [the Slop task](terminal.kn) with a trailing
`--tty IN OUT`. The task marks both descriptors close-on-exec before
starting helpers. After the workspace greeting and raw mode setup, the
launcher writes byte 1 to the control pipe to release the first frame.
The new workspace form starts in raw mode and skips the greeting.

The task reads up to 4,096 input bytes at a time and writes ANSI frames
directly to the terminal. It samples the terminal size on input and
every 150 ms when idle, even without SIGWINCH. A lone Escape expires
after 50 ms. A CSI sequence can span slower reads. A resize, key,
timeout or active delivery triggers a redraw. Idle polls leave the
screen alone. The pipes carry diagnostics, file and delivery requests
and a final zero-length frame. Private recovery has separate pipes.

For replay without `--tty`, each little-endian input record starts with
three u32 values for columns, rows and byte count, followed by the bytes.
Zero requests a redraw. A count of 4,097 with no body expires a pending
Escape. Replies start with two u32 values for screen length and status,
followed by the ANSI screen. Bit 0 requests an Escape timeout. A zero
length ends the session. The [PTY test](pty_test.py) compares the direct
and replay paths, including a split CSI sequence and an oversized grid.

The renderer accepts the store path, optional
`--edit --local SLOT SESSION --rewind REWIND PRIVATE` and up to four
thread IDs. SESSION and REWIND are absolute executable paths. Tests
can supply `--edit TX RX WORKSPACE` instead, with two pipe descriptors.

Only the opt-in host passes `--deliver --local SLOT SESSION PROFILE`
before the rewind arguments in
place of the task's `--edit` arguments. Explicit Grok review uses
`--deliver-review` in place of `--deliver`. Bit 2 in the frame's pending
field requests another event after 150 ms of inactivity. Between input
and screen the task can emit a length of 0xffffffff, followed by a u32
header length, ASCII fields `verb slot thread token version index byte-count project`
and the payload. The adapter returns `result phase token seconds
count version selected running following draft-bytes queue-bytes live-bytes
offer-bytes seconds-left selected-file-count` plus LF, any recovered draft, the selected queued
text, the live payload and the offer, in that order. The lengths count bytes. The host consumes these
control records privately. Rebuild the task alongside the adapter.
The renderer requests [file selection changes](../watch/README.md#newly-selected-files)
directly from the Slop store. It accepts the bounded metadata only after
a successful child exit. Paths and file contents stay outside the
screen protocol.

For `inspect-local`, the adapter asks the controller to pause and select
the row. An `editing` response with files appends exactly 64 lowercase
hex bytes for the selected digest. The renderer sends that digest and
the count to the [store](../watch/README.md#review-queued-files) and
checks the file identity again after the store exits. Update the renderer,
adapter and store together. The adapter retains the older `inspect-row`
response for installed renderers that request a framed list.

For `active` the optional live payload is the 64-byte query digest and
32-byte turn ID from the verified receipt. A subsequent `waiting` update
repeats that binding, a little-endian u32 cursor and complete P3P2 frames
in arrival order. The cursor counts all previously forwarded frame bytes
including headers. The assistant offset counts only assistant payloads.
Slop checks both offsets and uses the same [event checks](../desktop/src/tool_event.kn)
as the desktop for label limits, transitions and timing. Zero bytes carry
no update. A single `!` retires the preview. The independent review can
remain active after preview loss. No provider input is parsed as a command
or written directly to the terminal.

An offer repeats the 96-byte binding followed by the 32-byte permission
ticket and exact description. An empty offer clears the previous one.
The index field on `dispatch` and on both decision verbs identifies the
one-based terminal pane. The payload of `deny` or `allow-once` echoes
the complete displayed offer. The host never looks up a new ticket to
answer in place of that echo.

The host saves the slave's exact termios state. Its cleanup path restores
that state, resets styling, shows the cursor, disables bracketed paste
and leaves the alternate screen on quit, trapped exit signals and task
failure. SIGTSTP exits cleanly. SIGKILL, abrupt loss of the terminal,
preexisting hidden cursor or alternate screen modes, and suspend/resume
are outside that guarantee.

## Rewind transaction

In either editing mode, press Ctrl+B then r or choose **Rewind last turn**
from Ctrl+K. The saved pane order must match the open panes. Finish any
sends and clear queued work first. Rewind accepts a completed, stopped
or failed turn with a saved final text reply. When saved files or visible
quotes exist, the review shows what the branch keeps and what stays in
the original only. Earlier messages keep their saved file bytes and
citation records. The final prompt and reply stay in the original with
their files and quotes. Missing file contents stay missing. Rewind
never reads the original paths. The [same storage limits as the desktop](../desktop/README.md#reviewing-a-rewind)
apply.

The [review](rewind.kn) shows the thread, outcome and original prompt.
It needs at least 56 columns and eight rows. A vertical bar starts each
line and a plus marks a continuation. Backslashes are doubled, line feeds
start new rows and other controls and non-ASCII characters appear as
`\u{hex}`. Use PgUp, PgDn, Up, Down or Home. Resizing returns to the
first page. Press Ctrl+R separately after the last page appears to
confirm. Bracketed paste, combined keys and the key that opens the
review cannot confirm it. Esc or Ctrl+C cancels. Tab cancels and
changes panes. Ctrl+Q quits.

Confirmation opens a branch immediately before that prompt. The branch
and the replacement pane are saved together, including when four panes
are open. Rust's terminal opens an additional pane. The Slop terminal
uses the desktop's replacement behavior. The original chat and private
draft stay available through Ctrl+O in the same session slot. Sibling
editors retain their drafts. Rewind never submits a prompt, reverses
changes to working files or recalls provider actions.

The [native caller](rewind_io.kn) runs the adjacent `.build/rewind` task
with an empty environment and a 15-second pipe deadline per request.
The process adapter supports Linux x86-64 and AArch64. The task implements the
[desktop transaction](../desktop/rewind_store.kn) with an additional
[delivery check](rewind_guard.kn) for a trusted private directory shared
by both clients.

The arguments after the workspace are `review`, `stage` or `confirm`, the one-based
pane, prompt ID and version, reply ID and version, one to four thread
IDs in saved order, the private directory and the 32-digit lowercase
workspace identity. Review returns the prospective branch ID, status
and prompt byte length on one line. Status 1 means completed, 2 stopped
and 3 failed. If any count is nonzero, the same line has four more
integers in order. They count files and visible quotes copied to the
branch, then files and visible quotes left only in the original.
The exact prompt bytes follow, then a private proof. Treat
prompt and proof as data. Never write them directly to a terminal.

Both write modes take a little-endian u32 proof length and the proof
bytes. They recheck the transcript, saved order, workspace and private
send state under lock. The terminal uses `stage`, which returns
`stage SLOT OLD_THREAD NEW_ORDER...` followed by LF. The viewer checks
the slot, original thread and every ID in the proposed order against
the review. The standalone `confirm` mode retains the length-prefixed
desktop preview. Both require byte 1 to publish. Closing the pipe before
that acknowledgement leaves both branch and pane order unchanged.
After an uncertain acknowledgement the viewer blocks further Rewind
and Send attempts until restart. Reopen the workspace to check the
saved order. There is no automatic retry.

The task takes all 16 desktop and 16 terminal send locks without waiting
and holds them through the transaction. It accepts existing private
drafts, refuses queues and unresolved releases and rejects running turns.
The terminal releases its own empty delivery controller before review.
The next delivery request acquires the slot again. Other open controllers
block the operation. The check only covers the supplied private directory.
Stopping a live turn remains a separate action.

[rewind_test.py](rewind_test.py) drives disposable terminals, native
transactions and an offline provider. It checks the Rust reference turns,
changed replies, private locks, competing writers, stale confirmations,
the 128 KiB prompt limit, a mismatched pane proposal, loss of the final
status and reopening the original directed selection. It also compares
the [Rust attachment and citation rows](../desktop/reference/rewind_material.kn),
changes binary content during review and checks single-row paging at 56 by 8.

## Reproduction and results

From the P3 root with the exports above, run

```sh
export CARGO_TARGET_DIR="$HOME/.cache/p3-agents/core/target"
bin/guard cargo test --locked --offline --bin omarchycode -- tui::grid::tests::splits_tile tui::transcript::tests tui::outbox::tests
bin/guard kern/send/check --rust
bin/guard kern/accounts/check --check-rust
bin/guard kern/store/refresh --check-harness
bin/guard kern/provider/check --rust
bin/guard kern/terminal/check --rust
bin/guard rustfmt --edition 2024 --check kern/terminal/reference.rs
bin/guard shellcheck -x -P SCRIPTDIR kern/terminal/check
bin/guard python3 -B tests/boundaries.py
```

[Provider tests](providers_test.py) compare five changes across 15 tables
with the Rust [selection fixture](../accounts/reference/selection.out).
They check simultaneous confirmations, lost replies, private recovery,
64 profiles, a changed pane order and a second session's delivery lock.
Four disposable terminals hand off 45 messages and a file to Claude.
They share the [desktop cases](../accounts/transfer_cases.py) for the
message limit, byte limit, a single oversized message and an all-error
history. The preview and the offline child's full input must match the
[Rust captures](../accounts/reference/transfer.out). Regenerate the
comparison with `bin/guard kern/accounts/check --check-rust`.
The test checks the saved transfer counts, reply, original draft
and retained files separately. It also drops a successful handoff
acknowledgement and opens the branch before the private copy exists.
Recovery tests cover a reversed multibyte selection, changed messages,
a paused queue in another pane, a second window and the 128 KiB limit.

For picker timings, create an empty private directory, link its `.build`
to the absolute terminal build directory, and run
`bin/guard python3 -B kern/terminal/providers_test.py DIR --measure`.
The test measures 50 opens and 50 moves at 120 by 22 cells with four
choices, then 64. Each open includes a workspace reload and a new
helper process. Both timings include pipe transport and frame decoding.

### Measure terminal handoff recovery

Run these commands from the repository root on Linux. Both versions
use the same Slop build and Rune sources. Give each run a fresh directory.

```sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
source kern/env.sh
bench=$(mktemp -d /var/tmp/p3-handoffs.XXXXXXXX)
mkdir "$bench/prior"
git archive a8c0b5b kern | tar -xf - -C "$bench/prior"
bin/guard python3 -B "$bench/prior/kern/terminal/build.py" "$bench/prior/.build/terminal"
bin/guard python3 -B kern/terminal/build.py "$bench/.build/terminal"
bin/guard python3 -B kern/terminal/providers_test.py "$bench" --measure-handoffs "$bench/prior/.build"
```

The test commits four handoffs and stops before their private saves.
It compares one, two and four visible panes with absent, small and
maximum-size sources. For each case it alternates launch order for
three warmup pairs and 20 measured pairs. The output gives median
milliseconds through the first frame and the private session's
`rchar` and `wchar` byte counts from `/proc`. This includes both process
starts and pipe transport. It excludes terminal emulator painting and
shutdown. Each pair must produce identical frames and leave the
private snapshot and workspace log untouched.

The geometry test, all three Rust transcript tests and both outbox tests passed.
The isolated [reference](reference.rs) uses the Rust 2024 edition and
locked dev dependencies at P3 `17b6341`,
including crossterm 0.29.0 and unicode-width 0.2.3. [freeze.py](freeze.py)
takes the actual geometry, resize, clip and transcript methods from the
Rust sources. It builds a disposable Rust store with the existing store
fixture functions and calls `Transcript::load`. An initial comparison
using only the message listing missed an attachment after message 116.
The captured Home view now includes the Rust file line. The 1,052 width
ranges are split across five Slop tables to fit 256 rows per table.
Without `--rust`, the check uses the committed captures.

[compare.py](compare.py) passed 96 geometry cases and 11 transcript
views, both Rust desktop workspace references, all 60 thread labels,
three pages of interleaved history, lock release during input, reload
after a torn log tail, controls, malformed events, duplicate IDs, empty
and missing layouts and the exact page limit plus one-byte overflow.
[pty_test.py](pty_test.py) ran the compiled task through disposable
pseudo-terminals, checked split, zoom, live resize, paging, search and
paste isolation, and compared the complete termios vector on return.
It checked the restore bytes on quit, last pane close, Ctrl+C, SIGTERM,
SIGHUP, SIGINT, SIGQUIT, SIGTSTP, invalid startup and broken reload. It
also checked that the store images were unchanged and pipes were refused.

[editor_test.py](editor_test.py) compares 17 screens with 18 frozen
Rust snapshots. In [the original trace](reference/editor.out) Rust
`String::pop` removes the accent and then the letter on separate
Backspaces. One Slop Backspace reaches the second result. Rust's
terminal also wraps only the last 65,536 scalars. Full-draft wrapping
can change the visible line starts for long drafts. Rune's desktop
Backspace can remove only a combining mark. The terminal deliberately
uses the same whole-grapheme unit in both deletion directions.
Selection, insertion away from the end, arrow motion, Delete and parking
on close extend the Rust terminal. The oracle checks Enter using LF
through Rust paste. Independent tests checked directed byte offsets in
the decoded KTB1 rows, grapheme movement, multirow selection, replacement,
deletion, resize, parked drafts, slot contention, two workspaces and
unchanged shared images. Negative cases included a stale revision,
a broken pipe, damaged storage, a changed parent or workspace, unsafe
directories, a busy slot and a recovered draft one byte over the limit.
The tests split UTF-8 and paste markers across packets, including after
an incomplete escape sequence. They checked literal control bytes, NUL,
malformed UTF-8, the exact 128 KiB limit, overflow, EOF and SIGHUP
during paste. The PTY cases checked terminal restoration on exit.

[grapheme_test.py](grapheme_test.py) drives the compiled editor and
checks the actual saved selections and text. [The Rust capture](reference/grapheme.out)
records the byte length after the original Backspace, then extended
grapheme offsets and the input in hex. The two large inputs are
reconstructed from the recipes in [reference.rs](reference.rs) and
only record zero and the boundaries from byte 65,532 onwards. The
capture uses Cargo's locked Unicode segmentation artifact and verifies
its Unicode version before writing any cases.

- The 25 short strings gave 265 checks of movement, directed selection,
  Backspace and Delete. On 16 strings Rust's last scalar started inside
  the final grapheme. Inputs include Indic conjuncts, Hebrew and Arabic
  marks, decomposed Hangul, emoji modifiers, keycaps, tags and flags.
- Rune's 853 Unicode 18 break examples gave 2,748 movements across 775
  accepted strings. The remaining 78 contained NUL. Each paste was
  refused and left the last checkpoint byte-for-byte unchanged.
- A 15-byte joined emoji starts at byte 65,533. A 131,072-byte draft
  starts with a 131,071-byte grapheme followed by a single ASCII letter.
  Both preserve reverse selection across restart and pane reordering.
  The latter refuses another byte and shows one ellipsis for the
  oversized grapheme.
- Additional cases cover changing flag pairs after a splice, a deleted
  separator, CRLF, vertical movement, narrow wrapping and migration of
  older caret and selection positions. Disposable PTYs exercise split
  UTF-8 input and a paste across 64 KiB in the second pane. The queue
  test deletes a flag and replaces an accented letter in a temporary
  edit while retaining an independent draft with a joined emoji.

The build imports the Unicode tables and rules directly. It takes the
checked source section of Rune's `rune/grapheme/scan.kn` through
`gb_scan`. Including the whole file gave E16 for the unused `gb_seek`
query. The terminal needs only the forward scanner. Explicitly selecting
`unicode-segmentation` as a second Cargo build package failed in Cargo's
feature resolver. The ordinary locked P3 library build already emits
that dependency and the fixture consumes its reported artifact.

[delivery_test.py](delivery_test.py) passed the direct delivery PTY scenarios.
They exercised the compiled terminal, session, controller, store, watcher
and receipt path with the [synthetic child](../provider/fixture.py)
using the Claude preset. The same child in Codex app-server mode and
the [offline Grok child](../provider/grok_fixture.py) each produced one
bound ticket and the expected saved assistant reply. No live provider
or real terminal was used.

- A repeated send key produced one ticket and one reply turn. The saved
  prompt and turn ID matched, other-pane typing survived and the reply
  appeared on completion.
- Editor-only mode ignored Send. Two holds, explicit Undo, typing,
  bracketed controls, a local command, SIGTERM and quitting before the
  deadline created no turn.
- A changed lean setting and a new predecessor blocked separate holds.
  A child thread and a different profile were refused.
- An occupied slot failed. Two private slots on one thread could type
  independently. The second release failed while the first ran. Stop
  kept the accepted turn and the newer draft.
- A disposable adapter suppressed watcher callbacks after dispatch.
  The real child completed. Reopening blocked Send, withheld ticket
  evidence kept the result uncertain and restoring it allowed Ctrl+Y
  to reconcile exactly one turn. New typing survived both restarts.
- Removing the watcher in a disposable build sealed absence, left no
  shared prompt and recovered the exact text in the private editor.

[opencode_test.py](opencode_test.py) uses disposable PTYs and the
[OpenCode Rust captures](../provider/reference/opencode/turns). The
terminal check compares the saved status, prompt, reply, cumulative
usage and interrupted tool rows after compaction. It checks the
terminal client, window slot, thread, route, predecessor and turn ID
against the accepted ticket. The stock child covers success without
preview, a nonzero exit after text and Stop while a tool is running.
A separate interrupted run drops the watcher's callbacks, then checks
that Ctrl+Y reconciles one saved reply after restart. The preview
assertions decode private table cells. Searching raw bytes gave a false
positive because the synthetic prefix `waiting` is also a column name
in the send table.

The [gated child](opencode_child.py) splits a UTF-8 emoji across writes.
The PTY edits a flag in the queue during preview, resizes, reorders
panes on restart and resumes a paused follow-up. It checks both saved
usage rows and the exact history delivered to the second turn. A
separate draft keeps its grapheme caret. Neither the preview nor the
reasoning event enters recovery. Other checks reject the wrong case,
relative paths, a changed folder identity and Grok review, and keep
viewer and editor-only sessions closed to delivery.

The full terminal suite ran with the original wire module at `17b6341`.
A separate replay of `closed` and `stock` supplied the four-name
`PRESETS` tuple in memory immediately after importing that module in a
disposable terminal adapter. Both passed. The replay covers the added
attribute only. It does not test any other unmerged desktop changes.

At the queue milestone, the [send checks](../send/check) compared 26 terminal and 27 desktop
snapshots and five restart cases against Rust. [queue_test.py](queue_test.py)
drives the compiled terminal through five disposable PTY scenarios with
a [local child](follow_child.py) whose completions the fixture controls.

- Save and cancel amendments, reject a local command, move and review
  items, preserve the ordinary draft and selection, pause a countdown,
  resume, type during the hold and withdraw to an empty composer.
- Interrupt a countdown and a temporary edit, reopen in a different
  pane order and block release on a changed route or predecessor.
- Fill all eight slots, refuse overflow and Stop the active turn while
  keeping the queue and newer text.
- Suppress acknowledgement of the second turn, settle its ticket after
  restart, check the third item's new predecessor and explicitly resume
  an amended multiline Unicode prompt. Compare the exact ticket texts.
- Hide the pane at its deadline, remove only the disposable watcher
  before resume, verify sealed absence and recover the unbound item
  without replacing either pane's newer typing.

[preview_test.py](preview_test.py) uses the [streaming fixture](preview_child.py)
and the actual compiled watcher. Its disposable PTYs cover the following.

- Compare eight [Rust transcript views](reference/preview.out) on an
  empty thread, including split UTF-8, growth, Home, End, scrolling and
  resizing down to an eight-column PTY. Check the saved replacement.
- Stream concurrently in two panes. Filter terminal escapes, C0, C1 and
  directional controls. Preserve the draft selection and queue amendment
  through polling. Reload, Stop one turn and start a fresh queued reply.
- Fail after provisional output during an edit, keep the saved error and
  reopen paused. Interrupt an accepted stream with SIGTERM and verify
  that the private tables contain no live text.
- Close, saturate or disable the reader and inject a wrong turn. Check
  the authoritative result, including 200,000 bytes of synthetic output
  against an undrained 8 KiB pipe.
- Withhold settlement, substitute a foreign digest, and withhold the final
  callback across a reload. Check that a late prefix cannot replace the
  final stored message.

[saved_test.py](saved_test.py) compares all 64 rows of a 70-call
history to the native reader. It checks missing and zero timers,
an older failed turn, a second pane, narrow screens, maximum labels,
control filtering, competing updates, paste isolation, restart and
the original draft selection. It measures 50 warm opens with a local
pipe, the locked read, layout and Python frame decoding included.

[activity_test.py](activity_test.py) compares six lines covering five
[actual Rust states](reference/activity.out). It splits the input at
every byte, checks the 512 KiB ceiling and verifies that a broken batch
cannot change delivery. Two synthetic final states use the copied test
adapter. The Claude fixture covers interleaved text, concurrent tools,
repeated results, cancellation, measured times and draft isolation.

[Launch tests](launch_test.py) compare six saved measurements with
[the Rust harness fixture](../store/reference/harness/cases.txt). They
check a 300-message history, competing windows, profile edits, selection
preservation, invalid records and a lost acknowledgement. Four disposable
PTY sessions send the same empty-history prompt through the native watcher
to [offline peers](../provider/fixture.py). The peers check the launch
options and supply distinct usage reports. The test checks the first
sample against [the Rust receipts](../provider/reference/receipt) after
changing the setting, compacting the store and reopening the terminal.
These inputs exercise reporting. Real context savings remain unmeasured.

To check the cost of a change outside the panel, build the two commits
with the same compiler and keep the executables at separate paths. Run
`bin/guard python3 -B kern/terminal/measure_history.py EARLIER LATER`
and repeat with paths reversed. The two persistent read-only viewers
share a disposable workspace. For each history length, compare 100
Ctrl+R frames and 100 alternating PgUp and End frames. The first process
to receive each key changes every two pairs. Timings include the pipe
and frame decoding. Startup and terminal emulation are excluded.

Run `bin/guard python3 -B kern/terminal/measure_history.py --captions BINARY`
to measure launch settings. Every other message has a saved measurement,
alternating default and lean. For 64 and 4,096 replies, the test times
100 reloads, panel opens and steps in each direction. It checks each
screen and times the same pipe and decoding path as the paired viewer.

Run `bin/guard python3 -B kern/terminal/preview_bench.py` for 100
alternating pairs per batch size. It compares cumulative UTF-8 and
ordered delta serialization for the same 64 KiB assistant stream.
Build the terminal first so `.build/preview-wire` is available. Timing
includes starting and closing the [shared decoder](../watch/README.md#shared-preview-decoder),
the local pipe and native frame parsing. It excludes provider execution,
terminal rendering and paint.

[review_test.py](review_test.py) uses the [offline Grok peer](../provider/review_fixture.py).
The two simultaneous requests use a disposable copy with separate child
cleanup locks. With one shared lock, the second offer could appear only
after the first expired. Both must now be visible before focus changes.

- Compare repeated requests and the maximum description to the frozen
  Rust permission strings. Exercise one allow, a fresh denial, scrolling,
  narrow refusal, resizing, repeated keys and split paste markers.
- Follow an allowed turn with a queued turn showing the same description.
  Require a new review, deny it and check both saved replies and the
  newer draft.
- Check closed defaults, invalid flags, synthetic preview lookalikes,
  embedded terminal commands and spoofed choice labels.
- Check expiry, blocked writes, copied objects, mismatched panes, tokens,
  turns and tickets, replacement immediately before a write, Stop and
  SIGTERM. Verify the paused queue and private draft after reopening.

The Rust provider freeze matched the checked-in traces. The provider
review replay passed 16 Rust cases, eight failure and expiry checks and
seven invalid launches. The OpenCode protocol replay also checked output
limits, invalid UTF-8, diagnostics, timeouts and rejected receipts.
To reproduce those focused checks, run the following with the same
environment as above.

```sh
bin/guard bash -euc '
work=$(mktemp -d "$TMPDIR/p3-review.XXXXXXXX")
trap "rm -r \"$work\"" EXIT
export TMPDIR="$work" P3_PROVIDER_REFERENCE="$work/provider-ref"
cargo test --locked --offline -p omarchycode --lib -- --ignored --exact provider::kern_reference::freeze
diff -ru kern/provider/reference "$P3_PROVIDER_REFERENCE"
kern/watch/build.sh "$work/.build"
python3 -I kern/provider/review.py "$work/.build/provider" "$work/.build/receipt"
python3 -I kern/provider/opencode_test.py "$work/.build/provider" "$work/.build/receipt"
'
```

Codex has one direct smoke turn. Grok review tests use synthetic direct
turns with and without preview and a queued turn with preview. The
general queue tests use the Claude protocol fixture. No live services
or real terminals were used.

The terminal checks, formatting, ShellCheck and boundary inventory passed on
x86-64 Linux with shared Slop master `e187492` and concurrent local
changes. The compiler SHA-256 was
`1aac585ec93cb54f6b11174e0e2346a6da57433b5cb3f3294e5a54a876be3a35`.
No public Slop edits were needed. The POSIX boundary supplies the raw
terminal operations missing from the task interface. The terminal check
uses its own temporary build directory and leaves sibling builds untouched.
