# Private composer recovery

[session.kn](session.kn) keeps unsent editor text and directed selections
on this device. It runs as a child of one desktop window. It never opens
the shared store, changes project drafts, appends a message or dispatches
a prompt. The [local workspace](../desktop/README.md#private-recovery)
uses the pipe API below through its GTK host. The [offline Metal
window](../desktop/PREVIEW.md) can also start this worker directly with
`--private`. Both require a private directory owned by the current user.

## Cross-target replay

Run `bin/guard kern/recovery/check --arm` on x86-64 Linux with
`qemu-aarch64-static` and `slop-cross` or `kern-cross` in the compiler
tree. The compiler needs AArch64 support for file changes. The current
private verification uses the local file adapters for this target.
The check builds both the session task and the interruption probe for
AArch64. The same Rust histories, private file checks and recovery
cases run on each target. Use `kern/recovery/check --rust` to regenerate
and compare the Rust reference files on the host.

## Build and try it

From the repository root on x86-64 Linux, with a private scratch directory
outside the checkout, run

```sh
source kern/env.sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
work=$(mktemp -d /var/tmp/p3-recovery.XXXXXXXX)
bin/guard "$KERN" build kern/recovery/session.kn --io --files --include "$KERN_TREE" -o "$work/session"
id=0123456789abcdef0123456789abcdef
printf 'put 0 1 42 0 1 5 0 5\nhello' | bin/guard "$work/session" "$work/private" "$id" desktop 0
printf 'list\n' | bin/guard "$work/session" "$work/private" "$id" desktop 1
```

The second process prints

```text
ready 1 1 1
rows 1 1
1 42 0 1 5 0 5
hello
```

The five bytes of `hello` have no trailing delimiter. The anchor is at
the end and the caret at the start.

## Window API

Start `session DIR WORKSPACE CLIENT SLOT` once per window with stdin and
stdout pipes. Use a dedicated, stable local directory under a trusted
parent. The last path component must be a real directory without a
trailing slash. The process creates it if missing. Pass the workspace's
128-bit ID as 32 lowercase hex digits, preserving leading zeroes. Pass
`desktop` or `terminal` as the client. The namespaces are independent.

Slot 0 reserves the first free slot from 1 through 16. An explicit slot
reserves only that slot and fails immediately if occupied. The process
holds an exclusive lock until exit. Close stdin at a command boundary
and wait for exit to release it. For a reconnect, request the original
slot explicitly. Never move to a different slot to retry a failed save.

In the original mode, read `ready SLOT REV COUNT` before issuing commands. The initial revision
of an absent snapshot is zero. Send one command at a time. Each header
is ASCII decimal fields separated by single spaces and terminated by LF,
with at most 383 bytes before LF. Text immediately follows its header
as exactly N UTF-8 bytes. Tabs, newlines and carriage returns are data.

| Command | Effect |
| --- | --- |
| `list` | Read all editors in snapshot order |
| `get P T B S` | Read the matching editor, if present |
| `put REV P T B S A C N` then text | Insert or update one editor, retaining the others |
| `clear REV P T B S` | Remove just the matching editor |
| `replace REV COUNT` then COUNT rows | Atomically replace all editors, including parked drafts. Zero rows clears the window |
| `checkpoint REV COUNT` then COUNT rows | Update the open panes in one save. Empty text clears that key. Other keys stay parked |
| `match REV COUNT` then COUNT rows | Return saved drafts for empty panes using the current pane numbers |
| `match-editors REV COUNT` then COUNT rows | Return the [desktop editor block](#desktop-editor-block) for the same matches |

A row has header `P T B S A C N` and N text bytes.

- P is a positive project ID. T is a thread ID and B the parent ID.
  Zero means absent. Match all three. For a new conversation (T zero),
  also match pane number S from 1 through 4. An existing thread can
  move to another pane without leaving a duplicate.
- A and C are the anchor and caret, respectively. Both are zero-based
  UTF-8 byte boundaries in the exact text supplied. Either direction is
  valid. Send `-1 -1` to default both to the end. Preserve the editor's
  offsets across display transformations such as rendering chips.
- An empty `put` keeps an editor with an empty selection. Use `clear`
  to forget it. Whitespace is preserved.

`match` and `checkpoint` take all one to four open panes in slot order
with distinct positive thread IDs. Both check the supplied revision.
The response to `match` uses the same format as `list`. A nonempty live
editor takes precedence. A checkpoint removes cleared editors first,
then updates or adds each nonempty editor. If a new editor would exceed
the limit, the previous snapshot remains intact.

Reads return `rows REV COUNT` followed by COUNT rows. A miss returns
zero rows. Writes require the last observed window revision. An accepted
write returns `ok REV COUNT` after publication and advances the revision
once, even for a clear of an absent key. The revision survives an empty
snapshot. A stale request returns `conflict REV COUNT` with the current
state unchanged. The process has consumed the input and accepts another
command. Read `list`, keep the local edit and resolve the conflict before
sending another write. Blindly substituting the new revision can lose
someone else's edits.

Invalid input, a busy explicit slot, corrupt state or a storage error
ends the process with status 2 and a diagnostic on stderr. Keep the
window's in-memory text. Reopen the same slot and read the snapshot
before retrying. A process can stop after rename but before `ok`.
In that case compare the observed revision and content with the pending
save. A missing acknowledgement alone cannot establish failure.

### Opening all panes together

Append `panes` to the session arguments for a fresh desktop or terminal
window. The task takes the same exclusive slot lock and returns
`reserved SLOT`. No editor data has been read at this point. Send
`open COUNT` followed by the same rows as `match`. A desktop client can
use `open-editors COUNT` to request the binary response instead.
Use one through four panes in screen order. The terminal may also send
`open 0` when its workspace has no threads.

After reservation the native workspace sends `inspect-view`. The session
worker signals `reading` only for an existing regular file that passed
ownership, link and mode checks. It then reads and validates the snapshot
and returns `checked`. If decoding fails after `reading` with exit status
2 and no reply, the window starts a fresh worker for the exact same slot.
The second worker must reserve that slot and accept `protect` before the
window can open. It rechecks the file, replies `protected` and holds the
lock until EOF. Any command on this protected connection is an error.
The window never submits a checkpoint in this mode.

After `checked`, the native workspace uses `open-view COUNT` for binary matches in
strictly increasing slots from 1 to 4, including gaps. It can then send
`read-view REV` for an `editors REV BYTES` reply. Version 1 returns zero
bytes. Version 2 returns the focused thread as a little-endian 64-bit
integer followed by four little-endian 32-bit values for column and row
split bits, rail width in thousandths of a point and the expanded flag.
`checkpoint-view REV THREAD COLUMNS ROWS RAIL EXPANDED COUNT` takes those
values in decimal followed by the normal pane rows. This checkpoint and
`match-parked` accept the same gaps as `open-view`.

On the first request the task reads the whole private table once and
validates its scope, checksum and editor data. The text command returns
`rows REV COUNT` with only the matches, addressed to their new panes.
A newer valid snapshot present when the task reads it supplies the
opening revision. A damaged snapshot stops the open. Wait for the full
reply before displaying any draft. Opening changes no saved row.

Use ordinary commands after this first reply. A later `match`, `get`
or write reads the current snapshot again. Compare revisions on reads
and supply the observed revision for every write. For an interrupted
save, reconnect in the original mode with the known slot and compare
the revision. Opening a fresh session cannot acknowledge an earlier
write.

### Desktop editor block

Desktop clients use `open-editors` on the first reserved read and
`match-editors` with the observed revision thereafter. The reply starts
with `editors REV BYTES` and a newline. Zero bytes means no matches.
Otherwise read exactly BYTES into one block and pass it to renderer event
104. No text encoding conversion is needed in the host.

Each record starts with a 40-byte little-endian header. The project,
thread and parent are three 64-bit integers. The pane, anchor, caret
and UTF-8 text byte count are four 32-bit integers. Exactly that many
text bytes follow each header. Pane numbers increase strictly. The
session checks the 256 KiB combined text budget before sending any
records. Four headers bring the maximum block size to 262,304 bytes.
A stale revision returns the usual conflict response.

### Terminal handoff queries

The terminal checks the branch, last message and transfer in the shared
workspace before proposing an original thread. In a freshly reserved
terminal session it can replace `open` with `open-sources COUNT ORIGINS...`.
Supply one origin ID per opening pane, in order, followed by the same
pane rows as `open`. Zero skips that pane. A positive ID requires an
empty top-level target distinct from its source. Use ordinary `open`
when there are no candidates.

The first reply is `offers REV MASK`, followed by the ordinary
`rows REV COUNT` and matching editors from the same private read.
Bit zero addresses pane one. A set bit requires a requested source
with a nonempty draft of at most 131,072 bytes in the same project,
and no private destination row. An explicitly saved empty destination
counts as occupied. No source body accompanies an offer. A source
separately opened as an editor still restores its own text.

Subsequent terminal queries each recheck the private revision. A
conflict returns the usual `conflict REV COUNT` and no text.

| Request | Reply |
| --- | --- |
| `occupied REV PROJECT THREAD` | `occupied REV FLAG` for a saved top-level key, including oversized or empty drafts |
| `eligible REV PROJECT ORIGIN DEST` | `offers REV FLAG` using the same eligibility check for one candidate |
| `take-source REV PROJECT ORIGIN DEST` | `rows REV COUNT` with zero rows or the single eligible source row and its exact bytes |

The terminal uses `take-source` only on explicit confirmation and keeps
the shared workspace read lock through the private checkpoint. If
publication fails, the existing unconfirmed-save behavior applies.
The session alone cannot establish a valid shared branch. These calls
reduce private data sent over the local pipe. The session holder can
still read its own data with ordinary editor commands.

### Deliberate clears in the terminal

`checkpoint-clears REV COUNT ORIGINS...` accepts one original thread ID
per pane, followed by the same editor rows as `checkpoint`. Zero keeps
ordinary behavior for that pane. At least one origin must be positive.
Each positive origin must differ from its destination, which must be
a top-level thread with empty text. The terminal supplies the branch
identity after matching the shared handoff or creating the branch.
The session verifies the private revision and all pane identities.
It has no access to the shared workspace.

Each deliberate clear creates an empty file named
`WORKSPACE.terminal.SLOT.cleared.PROJECT.ORIGIN.DEST` in the private
directory. Its name records local IDs and its mode is 0600. It takes
no editor slot. The session never follows a link at that path. An
unexpected object suppresses the hint and blocks overwriting the
marker. The marker applies to opening hints, `eligible` and
`take-source`. It leaves original and future drafts accessible via
ordinary editor commands.

After validating the whole batch, the session syncs the markers and
their directory before publishing the editor snapshot. The intent to
dismiss a hint can survive a failed or interrupted save. Several
dismissals can persist separately if the process stops while creating
their files. The editor snapshot still publishes as one unit. A
missing acknowledgement requires inspecting the saved draft again.

Preserve these files when moving a private directory. They last for
the life of the slot unless explicitly removed. The terminal cannot
infer a clear made by older builds. Removing a marker or rolling back
the private directory can restore a suggestion. Copying still requires
explicit confirmation.

### Terminal retry recovery

The [terminal](../terminal/README.md#recover-an-interrupted-retry) stages
one prompt per locked slot as `WORKSPACE.terminal.SLOT.retry.ktb` with
mode 0600. A temporary sibling ends in `.retry.pending`. This file is
private to the session. Preserve it with the normal editor image during
recovery. The ordinary editor format stays unchanged.

A pending record changes the initial terminal pane greeting from
`reserved SLOT` to `reserved-retry SLOT`. Open the panes normally,
then query the pending record. Each command uses the current private
session revision. The following commands apply only to terminal slots.

| Command | Meaning |
| --- | --- |
| `stage-retry REV ORIGIN MESSAGE VERSION` | Follow with one editor row for an empty top-level destination, exact text bytes and 32 lowercase hexadecimal receipt bytes. Preflight the entire next checkpoint. Sync the pending record without advancing the revision. |
| `retry-status REV` | Return `retry ALLOWED BASE PROJECT DEST ORIGIN PANE MESSAGE VERSION LENGTH`, then the 32 receipt bytes and the UTF-8 draft. |
| `accept-retry REV` | Publish the new editor and retire the offered record. An already installed matching editor at BASE + 1 only needs cleanup. |
| `keep-retry REV` | Reserve a fresh `.retry.N.txt` sibling and sync the text and directory before removal. Return `kept N` and then the ordinary success line. |
| `discard-retry REV` | Retire the offered record and preserve all editors. |

Stage, acceptance and discard reply with `ok REV COUNT`. Settlement
rereads the private image and checks the exact pending row against the
one staged or offered by this process. A changed record stops settlement.
ALLOWED describes the private editor only. The trusted terminal checks
the [shared receipt](../store/README.md#terminal-retry-receipts) under
a workspace read lock and holds it through acceptance. It requires the
expected workspace, project, branch and message, the original provider
and history tip, no intervening edits or provider switches, and no
conflicting draft. An unverified record stays separate. Copy and
discard each require an explicit choice.

These checks cover process interruption and cooperating writers.
Restoring an entire workspace and its private directory to the same
earlier snapshot can also restore an old pending record. The session
does not protect against a writer replacing both sets of evidence.
See the [interruption and compaction tests](../terminal/retry_test.py).

### Interrupted desktop handoffs

The desktop has four additional commands. The regular editor table and
terminal protocol are unchanged.

```text
handoff REV DEST CUT CONTEXT CHOICE K
<K recipient bytes><one editor row, including its exact text>
handoff REV DEST CUT CONTEXT CHOICE K PROJECT ORIGIN PANE BYTES
<K recipient bytes><BYTES live editor snapshot>
probe REV [BYTES]
pending REV [BYTES]
copy-offer REV PANE [BYTES]
```

Use `handoff` before acknowledging a new branch, while holding the
workspace writer lock. Supply the destination thread, last source
message, context revision, expected source choice version after the
fork, and 1 to 48 bytes of UTF-8 profile name. The editor row identifies
the original thread. Its text and both selection offsets must already
match the private checkpoint. The destination must have no parked editor.
An empty source with no saved draft needs no record. Success returns
`ok REV COUNT` without advancing the editor revision.

The desktop uses the second form. The session reads the live editor
snapshot from the replacement window, checks the destination project,
thread and pane, and compares that editor with the saved original.
Both forms produce the same receipt.

The private record is one KTB1 row in
`WORKSPACE.desktop.SLOT.handoff.ktb`. It uses the same lock, owner-only
permissions and atomic publication as the editor snapshot, with its own
`.handoff.pending` staging file. It contains only these fields.

```text
version workspace client window revision project origin destination cut context choice recipient
```

`pending` returns `none REV 0` or
`handoff REV PROJECT ORIGIN DEST CUT CONTEXT CHOICE DRAFT_BYTES K`
followed by K recipient bytes. Only the latest record for this slot
can match. Every later editor checkpoint makes it ineligible.

`probe` returns the same layout for display only. If the record is
absent or belongs to an earlier or later revision, it returns
`none REV 0` without reading the editors. This answer says nothing about
the current editor revision or integrity. A possible match requires
a fresh snapshot and a second record check. Both `pending` and
`copy-offer` always validate the full snapshot and requested revision.

With `BYTES`, wait for `panes REV BYTES` before sending the live snapshot.
A missing or expired record returns `none REV 0` immediately. Send exactly
the requested bytes, including the pane count line and one to four editor
rows in display order. The frame limit is 262,786 bytes. Live selections
must use explicit UTF-8 byte offsets. The session rejects malformed frames,
duplicate threads and trailing data. An occupied, missing or mismatched
destination, or insufficient space in the shared 256 KiB budget, returns
`none REV 0`. Otherwise the handoff header adds `PANE THREAD...` after K,
with one thread per pane. The recipient bytes follow the newline.
Omitting `BYTES` keeps the original response format and skips live checks.

On click, `copy-offer` returns the same offer as `pending`. A matching
offer includes a second reply, `editors REV SIZE`, and one binary editor
for the destination thread in pane 1 through 4. It keeps the original
UTF-8 bytes, anchor and caret. A missing or expired offer has no second
reply. This read leaves the saved editors and revision unchanged.

A private record alone cannot establish that the shared branch committed.
The [desktop](../desktop/README.md#recover-a-private-draft-after-a-handoff)
checks the workspace under a read lock and requires an explicit click
before copying via `copy-offer` and `checkpoint`. A failed or full private
snapshot can leave only the original saved. Neither store can detect
a coordinated rollback of both stores and their evidence.

### Autosave

Run `session timer` on a separate pair of pipes for the window's
[DraftSave](../../src/session/drafts.rs) schedule. Each input line
`EVENT NOW` uses a nonnegative monotonic millisecond timestamp. The
response is one integer line giving the remaining delay, -1 for idle
or 0 for due. Event 1 records an edit, 0 polls, 2 acknowledges a
successful save and 3 records failure. Schedule a wakeup for the
returned delay. Checkpoint after 400 ms of quiet or 2 seconds from
the first edit, whichever arrives first. Failure schedules a 5-second
retry. A new edit starts a fresh burst after failure. Only acknowledge
a save for the editor generation actually written. If a newer edit
arrived in flight, keep it pending.

### Desktop autosave

The desktop uses `session autosave` over separate pipes. Each request has
two little-endian signed 64-bit integers for the event and monotonic time
in milliseconds, then the 56-byte state from the last reply. Start with
56 zero bytes. The state holds seven signed 64-bit values in order.
They record the current generation, saved generation, generation being
written (zero when idle), pending flush flag, timer mode (idle, editing
or retry), first edit time and most recent edit or failure time.

Each reply has two little-endian unsigned 32-bit integers followed by the
next state. The first integer requests no action (0), a write of the
current editors (1) or completion of the waiting callback (2). The second
gives the wakeup delay in milliseconds. Zero cancels the wakeup.

| Event | Meaning |
| --- | --- |
| 0 | Poll the deadline and request one write if due |
| 1 | Record an edit, including one made during a write |
| 2 | Acknowledge the generation in flight |
| 3 | Report a snapshot or write failure and arm the retry |
| 4 | Wait for the latest generation before leaving the view |

A waiting flush immediately requests another snapshot when an older
write succeeds. Otherwise a newer edit retains its deadline. A failure
ends the waiting flush with its error. The desktop keeps the error and
callback locally. The timer receives no editor contents. Replaying a
request with the same state returns the same decision, so the host may
replace a stopped timer before acting on a reply. Only the session worker
holding the window lock writes drafts.

## Native format and durability

Each window has a KTB1 table named `WORKSPACE.CLIENT.SLOT.ktb`, a
persistent `.lock` sibling and a temporary `.pending` sibling with the
same stem. The directory must be mode 0700. All three files must be
regular, single-link, mode 0600 and owned by the directory owner.
Final symlinks are rejected. Parent directories and cooperating writers
must remain trusted and stable. Owner-only permissions do not encrypt
the contents or protect them from another process running as that user.

The ordered KTB1 columns are

```text
version workspace client window revision project thread parent pane anchor caret draft
```

`workspace`, `client` and `draft` are text. All other cells are signed
64-bit integers. No cell is null. Every row repeats the format version,
workspace, client, slot and positive revision. Row zero has an empty draft.
Version 1 uses six zero integers in its editor fields. Desktop version 2
stores the five view values above in order followed by a reserved zero. It keeps the revision
and scope even after a clear. Each remaining row holds one editor.
A mismatched identity, unsupported version, invalid checksum, repeated
key, malformed selection or unexpected layout stops recovery before
any replacement.

Under the window lock, the task validates and encodes the complete
candidate in memory. It creates a fresh private staging file in the same
directory, writes and syncs it, closes it, renames it over the old
snapshot and syncs the directory. A failed or interrupted save can leave
an owner-only staging file. Reads ignore it. The next save checks and
removes it before staging. A corrupt committed file is never silently
overwritten.

## Rust comparison and limits

[The Rust fixture](../../examples/kern_core_reference_recovery.rs) uses
the real [Session](../../src/session.rs) reserve, save, load and drop
operations in two disposable stores, and the product timer source with
controlled timestamps. The private fixture payload uses Rust `Target`
and follows [pane matching](../../desktop/src/layout.rs). The existing
[desktop session](../../desktop/src/session.rs) restores the caret at
the end. Directed selection and revision checks are native extensions.
The fixture carries those fields through Rust serialization. Dedicated
native controls exercise malformed offsets and stale writes.

The window holds at most 68 editors, corresponding to four open and
64 parked panes. This is a text recovery layer, independent of pane
layout. It does not restore attachments, quotes, rich marks, queued sends,
timers, focus or provider state. The terminal namespace has the same
editor API, without the terminal grid's additional validation. There is
no legacy session import yet. KTB1 text
rejects NUL. Both expanded draft bytes and the encoded image are bounded
by 16 MiB. Rust's legacy serialized limit can fit a different amount of
text. A crash before a checkpoint can still lose the newest edits.

### Checks

Verified against P3 `c04174a` with the Rust fixture at `2f726d4`.
The shared Kern checkout was at `ae5d6dc` with local changes. The tested
compiler's SHA-256 was
`e9c41264b6a21acf9b1e2f54e985933274aeed47a103fa42129fe624506b8b58`.
This layer needed no Kern compiler or runtime changes.

```sh
bin/guard cargo test --locked --offline --test workspace -- simultaneous_sessions_and_a_failed_save_preserve_the_first_draft
bin/guard cargo test --locked --offline --lib -- session::drafts::tests
bin/guard rustfmt --edition 2024 --check examples/kern_core_reference_recovery.rs
bin/guard cargo clippy --locked --offline --example kern_core_reference_recovery -- -D warnings
bin/guard kern/recovery/check --rust
bin/guard python3 -B tests/boundaries.py
```

The default check uses frozen data. With `--rust` or inside `kern/verify`
it also regenerates and compares every file. [compare.py](compare.py)
checks seven window histories, both exhausted client namespaces, 37
timing observations, concurrent slot exclusion, stale edits and clears,
18 invalid requests, four invalid identities, 14 corrupt snapshots,
three swapped scopes, private file modes and links, revision exhaustion,
68 editors and the 16 MiB boundary. A child-only file size limit forces
a short write. A disposable instrumented build is killed after write,
file sync, close, rename and directory sync. Each restart must return
the complete old or new two-editor transaction. Physical power loss
and other platforms have not been tested.

### Private blank panes

The Metal desktop saves a version 3 view when the window needs a blank
pane. Each visible row has a physical slot from 1 to 4. A positive thread
keeps its own identity when moved. A blank uses the project, parent and
physical slot together. The provider is stored with the visible blank.
Only the primary window updates the shared layout. Secondary windows keep
their own order. Hidden editors keep their text and directed selections.

After reserving and inspecting the slot, read `preview-view` before
opening the editors. A version 3 response has a 40-byte little-endian
header followed by one to four 80-byte records. The header contains the
focused slot (u64), two split ratios (f32), rail width, expansion flag,
record count and primary flag (four u32 values), then the last project ID
(u64). Records hold project, thread and parent (three u64 values), provider
byte length and physical slot (two u32 values), then 48 zero-padded provider
bytes. Real threads have zero provider length. The first two versions
remain readable. Keep older clients away from upgraded private sessions.

A pending claim freezes the saved view. Resolve the shared receipt before
binding a new thread or project, or abort only after proving absence.
A file selection moves in two steps. Copy and check its digest before
binding, then retire the original and acknowledge cleanup. Recovery never
dispatches a prompt. If the worker cannot establish the outcome, preserve
the recovery directory and the workspace together.
