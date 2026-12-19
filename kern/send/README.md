# Local text sends

[controller.kn](controller.kn) runs on two pipes, one child per window and
workspace. The desktop supplies events and a monotonic clock. It can keep
editing while a send is held, inspect the queue, undo a send and reject a
stale timer without opening the store. This build has no file, network,
worker or provider capability. Use the [durable build](#durable-window-api)
for private restart recovery. Both builds run the same event rules.

## Try a countdown

From the project root on x86-64 Linux, run

```sh
source kern/env.sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
work=$(mktemp -d /var/tmp/send.XXXXXXXX)
bin/guard "$KERN" build kern/send/controller.kn --include "$KERN_TREE" --io -o "$work/send"
{
  printf 'open 0 1 41 0 0 0 0 0\nedit 0 1 41 2 0 0 0 5\nhello'
  printf 'start 0 1 41 0 3 7 0 0\nsaved 500 1 41 5 0 0 0 0\n'
  printf 'tick 3499 1 41 5 0 0 0 0\ncancel 3499 1 41 5 0 0 0 0\n'
  printf 'view 3500 1 41 0 0 0 0 0\n'
} | bin/guard "$work/send" desktop
```

Use `desktop` or `terminal`. For a live controller, keep stdin open.
Send one event at a time and read its entire reply. Read the returned
identities instead of predicting their values. The sample uses a fresh
process and simulates a 500 ms save. It undoes the send with 1 ms left.
The last reply contains `hello` in the composer and an empty job.
[compare.py](compare.py) includes a working client and complete histories.

## Pipe contract

Each request is an ASCII line ending in LF, then exactly N bytes without
a separator. Use one space between fields.

```text
VERB NOW PANE THREAD KEY ARG ROUTE AFTER N
```

- NOW is monotonic milliseconds for the entire window. Use the delivery
  time of a callback, even when a timer fired late. A backwards reading
  returns `clock`. Schedule the next wake from the remaining time.
- PANE is 1 through 4. THREAD is a positive workspace-local thread ID.
  Bind an existing thread before sending. Close the child when switching
  workspaces and invalidate all callbacks from its process generation.
- ROUTE and AFTER are opaque handles interned by the host for the **full**
  route and predecessor identities in [DeliveryTarget](../../src/run.rs).
  Never truncate a digest or reuse a handle for a different value. Zero
  AFTER means no previous accepted turn. Zero ROUTE means unbound.
  The host resolves these values at submit and again before release.
- Use zero for unused fields. Numbers are nonnegative signed 64-bit
  decimals. For the file-free controller N is zero except for `edit`
  and `amend`. Send UTF-8 as is,
  including line breaks and whitespace. A malformed frame, header over
  255 bytes, truncated body or N above 262145 ends the task with status
  2. A complete but invalid text event returns `invalid`. Keep the
  editor's local copy until the requested action succeeds.

Every reply starts with

```text
RESULT PANE THREAD TOKEN PHASE LEFT SECONDS VERSION RUNNING COUNT SELECTED STOPPING RETRY DRAFT GATE FOLLOW
```

The fields describe the addressed slot after the action. A `scope` error
reports its actual binding. TOKEN identifies one send, VERSION one queue
revision, DRAFT one composer revision. RETRY is the token of a restored
draft or zero. RUNNING permits automatic continuation after success.
SELECTED is the terminal's zero-based queue cursor. STOPPING and GATE are
flags. FOLLOW distinguishes a queued job from a direct submission.
LEFT is the remaining milliseconds or -1 outside a countdown.
SECONDS rounds positive remaining time up for display. Phase 1 shows the
full interval but has no wake until the save succeeds. For phase 2, wake
at the next second boundary or at zero. Bind each wake to the captured
pane, thread and token. Re-read after a move.

The file-free protocol adds rows on `view`. A bound controller can also
[return rows with an event](#bound-pane-queries-and-event-rows).
Read the composer, job and COUNT queue entries in
order. Text rows have a header `ROUTE AFTER N` followed by N raw bytes.
A [terminal file binding](#terminal-file-bindings) adds two header fields.
The file-free `desktop-ui` mode and durable `bound-ui` mode add a fourth
field to queue row headers only. It counts the UTF-8 bytes immediately
after the original body that form the visible excerpt, at most 560.
The controller trims Unicode White_Space, takes up to 140 scalars and
replaces control characters with spaces. The stored prompt stays intact.
The durable desktop uses `bound-panel` for the same selection behavior.
Row headers keep their ordinary fields. After the rows of each complete
view, the controller writes a little-endian u32 payload size followed by
the thread and queue version as two little-endian i64 values. Each queued
entry contributes a little-endian u32 byte count followed by its excerpt
in queue order. The payload is 16 to 5092 bytes. Status-only replies
omit it. The [renderer](../desktop/src/outbox.kn) validates the packet
and copies only the selected excerpt into the visible row.

The [Rust fixtures](reference/excerpts.json) cover plain submissions.
After a move, the selected index follows the moved row. After a withdrawal
it points to the replacement at the same index or to the new last row.
Composer and job headers, snapshots and other protocol modes are unchanged.

The terminal keeps a direct hold in the composer and a held follow-up
at the front of the queue until release. The desktop moves the held
text into the job row. A desktop follow-up can advance while another
draft is in progress.

### Editor and pane events

| VERB | KEY | ARG | Effect |
| --- | --- | --- | --- |
| open | 0 | 0 | Bind an empty slot, rejecting duplicate thread IDs |
| view | 0 | 0 | Read exact bytes and current identities |
| move | expected destination thread or 0 | destination pane | Swap the two bindings including jobs and queues. Reply describes the new location |
| close | 0 | 0 | Unbind only an empty idle pane |
| gate | 0 | 1 or 0 | Block or unblock release and new submissions. A blocked completion pauses the queue |
| edit | DRAFT | 0 | Replace the entire draft, including with empty text. Cancels a terminal direct hold |
| start | TOKEN or 0 | DRAFT | Submit the current text with ROUTE and AFTER, or queue it if busy and eligible |
| retry | RETRY | DRAFT | Explicitly start a new countdown for an unchanged recovered draft, with a freshly confirmed target |

`local` identifies a first word of `/brain` or `/github` using Unicode
whitespace. The host owns local execution and clears the same draft
version on success. A local command cannot enter the outbox. A plain
`$organize-threads` prompt has no organizer flag here. Both clients
disallow inserting that trigger through a queue edit. Direct submit
requires nonblank text of at most 131072 bytes without NUL. The larger
edit bound accepts recovered drafts that still need shortening.

### Send lifecycle

Use the current TOKEN as KEY for each job callback. The host must keep
the original token on delayed events. Substituting the latest token can
release a replacement turn.

| PHASE | Event and effect |
| --- | --- |
| 0 idle | A direct start returns `save` with a fresh TOKEN |
| 1 saving | Checkpoint the private text, then send `saved` to arm a full 3000 ms. Send `failed` to restore it |
| 2 held | `tick` returns `held` before the deadline and `ready` at or after it. `now` requests early release. A second terminal direct start does the same |
| 3 ready | Checkpoint removal of this hold only. On failure send `failed`. On success send `release` with current ROUTE and AFTER. A mismatch restores the text or pauses the queue |
| 4 released | The host can inspect the job row and attempt one transaction. `reject` recovers unrecorded input. `ack` with the new turn handle in ARG records acceptance and advances eligible siblings |
| 5 active | `done` completes successfully and may start another hold. `error` pauses the queue. Desktop can restore the failed text for retry when the composer is empty |

`ready` only requests a checkpoint. Only a successful `released` result
allows handoff. The store transaction must still verify the full
destination atomically. Never retry an uncertain commit as a rejection.
Reconcile it with the store first. Acknowledging the same token twice,
releasing it twice or delivering callbacks for a replaced job returns
`stale`. First desktop sends advance only items awaiting their worker.
Other sends advance siblings sharing the original predecessor.

`cancel` undoes an unreleased job. If new typing occupies the composer,
a desktop undo restores the old text at the paused queue head. A direct
send recovered there has no delivery authority. Withdraw and review it
before resubmitting. `stop` cancels a hold or requests that the host stop
an in-flight worker. It pauses continuation and still accepts the racing
acknowledgement and completion. A delayed cancel cannot stop a live turn.

### Queue events

Use VERSION as KEY and the zero-based row index as ARG for `earlier`,
`later`, terminal `select`, `withdraw`, `begin` or `amend`. Send `begin`
before showing a queued editor. This pauses the queue and takes back a
held follow-up. Use the **returned** SELECTED and VERSION for `amend`.
Abandoning an edit leaves the queue paused. An occupied composer blocks
withdrawal and pauses the queue. A valid amendment preserves
the original target, pauses the queue and reclaims a held desktop
follow-up ahead of the edited item. An unsubmitted direct hold blocks
that desktop edit. Use `pause` or `resume` with ARG zero. A successful
resume while idle starts a fresh hold. Terminal queue timers arm directly
on success or resume. Keep queue changes checkpointed in the host.

There are eight normal queue slots and a ninth for recovery. A first
desktop job admits early follow-ups before acknowledgement. A released
desktop follow-up requires acknowledgement before another can queue.
Terminal Enter also adds to a paused queue. The UI maps Escape to undo
a hold, withdraw a queued item or stop an active turn as appropriate.

## Evidence and limits

The Rust baseline is P3 `ae92c95`, using the locked dependencies, Rust
2024 edition and the dev profile. The reference and channel checks are
at `858d97c` and `91adabd`. The x86-64 Linux run used a shared Kern tree
at `de16e57` with local changes and compiler SHA-256
`5627c1c443bd298f41dbb43db6db0952599ed7b05a41846ac203ad9c27c34dd1`.
No changes to the public compiler were needed.

From the project root with the environment above, run

```sh
bin/guard cargo test --locked --offline --bin omarchycode -- tui::outbox::tests
bin/guard kern/send/check --rust
bin/guard kern/core/check
bin/guard python3 -B tests/boundaries.py
bin/guard rustfmt --edition 2024 --check examples/kern_core_reference/send.rs
bin/guard cargo clippy --locked --offline --all-targets --all-features -- -D warnings
bin/guard python3 -B kern/send/freeze.py "$work" --lint
diff -qr kern/send/reference "$work/reference"
```

The default check reads the frozen traces. With `--rust` or under
`kern/verify`, [freeze.py](freeze.py) also rebuilds the reference in a
disposable directory and compares every file. It inserts the private
methods into a [small host](../../examples/kern_core_reference/send.rs)
at named boundaries. This avoids changing the production crates or
linking the GUI. The Rust compiler links the actual library. The lint
invocation checks the assembled fixture with Clippy and warnings denied.

- The 27 desktop snapshots exercise [queue operations](../../desktop/src/outbox.rs),
  [queued edits](../../desktop/src/outbox/edit.rs) and
  [countdown and release](../../desktop/src/unsend.rs). The real release
  channel has an inert receiver. A second release must fail.
- The 26 terminal snapshots use [the outbox](../../src/tui/outbox.rs)
  and [direct holds](../../src/tui/hold.rs). A synthetic target supplies
  the thread destination. Session saves succeed in memory. The host
  retains released bytes for inspection.
- The comparison covers running state, queue length and ordering, displayed
  seconds and every byte of the draft, job and queued text. The test host
  supplies the event times, early release boundary and synthetic completion
  events. The terminal fixture samples freshly armed timers. Native tests
  exercise late and stale wakes, the exact deadline, clock rollback and
  the signed maximum.
- Additional tests cover two panes, wrong identities, delayed events,
  route and predecessor changes, new typing, revoked edits, full queues,
  retry, stopping, failed saves, blocked release, commands, Unicode,
  byte limits and ten malformed frames. Four deliberately wrong builds
  must produce specific wrong answers for token, time, route and sibling
  checks. The existing core suite retains all 21,226 frozen cases.

## Durable window API

Use the same checkout and environment as above. Build a separate binary
with file access. For a new synthetic workspace, start it with

```sh
bin/guard python3 -B kern/send/build.py "$work/durable"
workspace=0123456789abcdef0123456789abcdef
bin/guard "$work/durable" "$work/private" "$workspace" desktop 1
```

[build.py](build.py) assembles the native task from the file-free
controller, [private session helpers](../recovery/session.kn) and
[state](state.kn), [snapshot](snapshot.kn) and [release](durable.kn)
procedures. It checks the source boundaries and qualifies conflicting
field names for the table codec. Python is only needed at build and
test time. The resulting program uses files and pipes directly.

### Connecting a desktop window

1. Run `durable DIR WORKSPACE CLIENT SLOT` with separate stdin, stdout
   and stderr pipes. Use a stable, trusted local parent for DIR. WORKSPACE
   is 32 lowercase hex digits. CLIENT is `desktop` or `terminal`. Match the
   private editor window's slot 1 through 16 if already assigned. Slot 0
   takes the first free slot. An occupied explicit slot fails immediately.
2. Read `ready SLOT T1 T2 T3 T4`. Each T is a thread ID or zero for an
   empty pane. Request `view` on every bound pane. Bind empty panes with
   `open`. The saved pane numbers may differ from today's layout. Match
   the thread first, then use `move` with both expected identities.
3. Use the [pipe contract](#pipe-contract) for all events. Every accepted
   change to restartable state is published before the reply. Keep the
   user's edit locally until the reply, including when changing a queue
   entry. Read-only requests and ticks need no checkpoint. After `save`,
   send `saved` with a fresh NOW to begin the grace interval. The client
   may finish its other editor checkpoint first. Use `failed` if it cannot.
4. Treat this child as the owner of text for its bound thread while
   connected. The separate editor session owns selection and may have
   another copy of the text. Compare copies on reconnect and keep any
   differing draft available for review. Never overwrite newer typing
   or reconstruct a send from the editor file. On a broken pipe or exit
   discard callbacks and handles from that process, reopen the **same**
   slot, and inspect it before retrying any change.

Each identity command uses the ordinary event header, with unused fields
zero, a valid pane and the body length in N. It has a single-line reply
instead of the normal state header.

| VERB | Input | Reply |
| --- | --- | --- |
| `intern` | 64 lowercase hexadecimal bytes of a full 32-byte digest as the body | `handle ID` or `handle -1` if invalid or full |
| `digest` | KEY is a handle | `digest HEX` or `digest -` if absent |
| `ticket` | PANE, THREAD and KEY identify the phase 4 job and its TOKEN | `ticket HEX` or `ticket -` if unmatched |

Intern the full resolved route and previous turn digest before supplying
ROUTE and AFTER. Use AFTER zero only for no predecessor. Handles range
from 1 to 4096 per child. Equal digests share a handle. Handles do not
survive restart. Resolve recovered handles with `digest`. The desktop must
derive these identities from the same canonical data as the transaction
owner. A positive handle or a thread number alone cannot prove a match.

### Bound pane queries and event rows

These commands work in `bound`, `bound-ui` and `bound-panel` modes.
Send a valid pane placeholder, the thread and NOW. Set the remaining
fields to zero except for the editor length and body on `attach+`.
The controller resolves the thread against its current
slot map, including restored jobs and moves.

| Command | Result |
| --- | --- |
| `inspect` | A complete `view` at the actual slot, or the single line `empty` without allocating a slot |
| `bind` | The same view for an existing thread. A new thread takes the first free slot and is checkpointed before the view. If all four slots are occupied the reply is `full` |
| `attach+` | Bind and compare the current editor against the saved draft. Return the decision and view together, or `full` |
| `vacant` | Send thread zero. Receive `empty` if all four slots are free or `busy` otherwise |

The desktop sends the editor as UTF-8 without NUL bytes. The controller
validates it before allocating a slot. It never stores the comparison
text. Two different nonempty drafts yield `draft-conflict`. For a
released job the result is `restore-release` if a saved draft should
fill an empty editor, otherwise `reconcile`. For other jobs the same
two cases yield `restore` and `ready`. An existing binding keeps its
draft, queue and release ticket unchanged. No decision starts a send.

Append `+` to a bound thread event such as `edit+` or `saved+` to get
its ordinary status and state header followed by all the rows of a
`view`. Even a refused edit returns the current rows. The result uses
one clock sample. The same publication and claim rules apply before
the reply. Send the exact pane and thread. A mismatched scope or a
suffixed `open`, `close` or `move` ends the connection.

For `start+`, `retry+`, `release+` and `queue-files+`, append the full
route and optional predecessor digests after the event body. ROUTE and
AFTER now carry byte lengths, 64 for the route and 0 or 64 for the
predecessor. N includes both lengths. Only `queue-files+` takes a body
before the digests. An invalid pair returns `target` without consuming
a handle. Other suffixed events use zero for both lengths. The original
unsuffixed operations continue to accept process-local handles.

### Handoff and reconciliation

For the native store use the [bound protocol](#bound-watcher) below.
These manual receipt events remain available for hosts that already
provide their own authoritative transaction.

The durable controller replaces the volatile `ack` and `reject` events.
Both old verbs return `receipt` without changing the job. The new events
use normal state replies.

1. At `ready` (phase 3), refresh the destination, then call `release`
   with KEY equal to TOKEN and the current ROUTE and AFTER. Keep private
   text until this succeeds. A changed route or intervening turn restores
   the text or pauses the queue. `conflict` keeps the hold intact. Another
   window has the thread lock or an unresolved release for this thread.
   Wait for reconciliation, refresh the target and require another
   explicit decision. Do not bypass a conflict by changing slots.
2. Only a **new** `released` response permits one attempted handoff.
   Read `ticket` and `view` before proceeding. Use the full scope
   (workspace, client, window slot, thread, TOKEN, 32-hex ticket), the
   exact job bytes, route and predecessor to identify this attempt.
   The ticket is a random local correlation ID. It is separate from
   the store's turn ID. The host must arrange an authoritative association
   with the store result and verify the target atomically at acceptance.
   Neither the controller nor its ticket calls a provider or the store.
3. For a confirmed acceptance, intern the new turn digest. Send
   `confirm NOW PANE THREAD TOKEN NEW ROUTE AFTER 32` followed by the
   32 ASCII ticket bytes. ROUTE and AFTER are the **original** job
   handles in this child. NEW must be positive and different from AFTER.
   In a live window `active` permits subsequent `done`, `error` or `stop`.
   After a restart `reconciled` consumes the release, advances only the
   eligible siblings and keeps the queue paused. There is no running job.
4. Only if the owner proves that acceptance did not happen and cannot
   still happen, send `absent NOW PANE THREAD TOKEN 0 ROUTE AFTER 32`
   and the ticket. `recovered` returns the unsent text to the composer or
   a paused queue without replacing newer typing. A stale ticket, token,
   route or predecessor cannot complete a different release.
5. An uncertain result stays in phase 4. This includes a lost reply to
   `release` or a crash after handoff. On reconnect phase 4 permits
   inspection, draft editing and receipt reconciliation. It returns
   `uncertain` for send and queue actions. **Never hand off from a
   recovered phase 4 row.** Missing evidence is insufficient for
   `absent`. After losing the reply to a receipt, reopen and inspect the
   same ticket. If it remains, repeat only the authoritative receipt.
   If it is gone, do not send again.

`discard` takes the current queue VERSION as KEY and zero-based index
as ARG. It removes just that item, pauses the queue and returns
`discarded`. Rows with files require `withdraw` to restore the text and files.
An armed desktop follow-up is a separate job. Cancel it explicitly.

### Terminal file bindings

A bound terminal can submit `queue-files` with the same TOKEN, DRAFT,
ROUTE and AFTER as `start`. Its 65 bytes contain the lowercase hexadecimal
selection digest and a single byte for the count (1 through 100).
[The host](../terminal/file_relay.kn) saves the immutable private KTB1
image before requesting admission. It releases the draft copy only
after the queue owns the prompt and selection. The reverse transfer
saves the draft copy before removing the queue entry. On reconnect an
exact duplicate can be removed according to checkpoint ownership.

For a queued selection or its released job, `view` returns the row header
`ROUTE AFTER N FILES DIGEST` followed by N bytes of text. In a format 2
terminal snapshot the route cell for that row holds the 64-byte route,
64-byte selection digest and a three-digit decimal file count, in order.
The other cells are unchanged. Bare text routes and older snapshots
remain readable. Older controllers refuse the extended route length.
Keep the controller, terminal and POSIX host from the same build.

Editing changes the text in place. Reordering and dispatch transfer the
entire binding. Before release the host reopens the selected image and
[the store](../watch/README.md#newly-selected-files) recomputes the
destination over the exact selection. A missing or changed file blocks
that release. Sealed absence puts the original row back at the paused
head. Confirmed acceptance retires only the matching private copy.
A lost response to a release requires the same ticket reconciliation
as any text release. No timer is restored.

### Restart image and ownership

A window holds an exclusive advisory lock on
`send.WORKSPACE.CLIENT.SLOT.lock`. Each complete replacement writes a
KTB1 table to a fresh `.pending` sibling, syncs and closes it, renames
it over `.ktb` and syncs the directory. The child checks the previous
committed bytes before replacement. An abandoned stage is ignored on
read and removed only after validation on the next write. All final
files must be regular, single-link, owner-only 0600 under a 0700
directory with matching owner. These are local permissions, without
encryption or protection from a process acting as the same user.

Before release the controller locks `send.WORKSPACE.thread.THREAD.lock`
and checks up to 31 other window snapshots across both clients for
unresolved releases. The lock spans the live turn until completion or
rejection. After a crash the pending row protects the thread. A valid
workspace directory must be shared by every participating window.
Writers on another device require the store's own concurrency checks.
A malformed snapshot or I/O error can stop the process with status 2.
Preserve its files and in-memory edits. Never interpret corruption as
an empty queue. Use a trusted local filesystem with stable parents,
advisory locks, atomic rename and directory sync.

The column order is

```text
format workspace client window serial pane thread kind position route predecessor ticket follow waiting text
```

The scope and serial high-water mark repeat on every row. Workspace,
client, route, predecessor, ticket and text are UTF-8, with empty
strings denoting absent identities. All other cells are signed integers.
Manual receipt windows write format 1 and bound windows write format 2.
Either mode can read saved drafts and text queues. File queues require
the bound terminal protocol. A pending release requires
its original receipt protocol. A kind 0 header precedes bound panes in ascending
order. Each starts with a kind 1 draft, then an optional kind 2 release
and up to nine kind 3 queue rows in one-based order. Position holds
the released TOKEN for kind 2. FOLLOW records a released follow-up.
WAITING links an early queue entry to that release until receipt.
The table is checksummed and limited to 16 MiB.

Like Rust, a direct countdown returns to an unbound editable draft.
When occupied, the first prompt goes to the paused queue head without
authority to resume. A held follow-up retains its full target at the
head. No countdown, active worker, automatic continuation or retry
permission survives. The projection is private to at most four bound
panes. The file bytes live in separate private tables. Rich text, parked
panes, legacy session import and provider execution stay outside this build.

### Durable replay checks

The recovery baseline is P3 `56214cb` with locked Rust dependencies.
[The new fixture](../../examples/kern_core_reference/send_recovery.rs)
uses [SavedPane::snapshot](../../desktop/src/session.rs) and real private
[Session](../../src/session.rs) reserve, save, drop and load operations
inside a temporary Rust store. The five frozen projections at `000884a`
cover the first hold, overlapping typing, acceptance, a held follow-up
and queue amendment. They retain the exact UTF-8 bytes and Rust target
digests. Rust's session serializer is confined to this fixture. The
terminal cases also check its separate held-draft and queue behavior.

Run the [checks above](#evidence-and-limits) with these additional
commands. The existing `bin/guard kern/send/check --rust` regenerates
the projections and runs [replay.py](replay.py) with fresh processes.

Run `bin/guard kern/send/check --arm` to build the durable controller
and its interruption test with SlopLang's AArch64 Linux backend. This
uses `slop-cross` or `kern-cross` in the compiler tree and runs both
executables with `qemu-aarch64-static`. It checks the stored reference
snapshots, locks, write failures and interrupted publication. The native
check covers the provider and store integration separately.

```sh
bin/guard cargo test --locked --offline --test workspace -- simultaneous_sessions_and_a_failed_save_preserve_the_first_draft
bin/guard rustfmt --edition 2024 --check examples/kern_core_reference/send_recovery.rs
```

The tests reopen each Rust case twice, check active and abandoned
thread claims across slots and clients, and verify that delayed,
duplicate, wrong-scope and mismatched receipts cannot consume a
replacement. They cover pane swaps, queue cancellation and replacement,
a collision at eight pending items, all four panes with their own
release, 36 recovered queue entries, duplicate tickets and tokens,
CRLF and multibyte text at both byte ceilings. The corruption tests
reject 26 damaged images and three scope swaps. Privacy checks include
file modes, links, a pre-existing stage, external replacement and a
45-byte write limit. A disposable instrumented build stops after write,
file sync, close, rename and directory sync for both release and
confirmation. All ten deaths must recover either the full prior state or
the full replacement, without issuing a delivery.

The durable run used x86-64 Linux and shared Kern `6934ee7` with local
changes. The compiler SHA-256 was
`2a73b6be262e979906496ecbee407df751ea2e681c18dbb45cf902a19e6d3cf1`.
No public Kern changes were needed. Receipt reconciliation and the
cross-window thread claim are native extensions tested with synthetic
outcomes. These checks do not establish end-to-end delivery guarantees
with an external store or provider. Physical power loss, other platforms
and live desktop integration have not been tested.

## Bound watcher

Use this path for a private window connected to the native store. Build
the controller with [build.py](build.py) and the watcher and composed
store with [watch/build.sh](../watch/build.sh). Keep the private window
directory separate from the store. Use the same trusted local binaries
and the same store directory for all participants in a workspace.

1. Read `store DIR workspace-id` once and open
   `durable PRIVATE WORKSPACE CLIENT SLOT bound`. Use the existing
   window and pane protocol. In this mode manual `confirm` and `absent`
   return `receipt` without changing state.
2. At enqueue and again just before release read
   `store DIR send-target THREAD PROVIDER`. It returns a Kern table
   with one row, `workspace route predecessor`. Verify WORKSPACE and
   send the full digests with [`start+` and `release+`](#bound-pane-queries-and-event-rows).
   A null predecessor has length zero. The store command initializes
   the ticket table on first use. Never
   rewrite a queued job's old target to force a match.
3. Only after a new `released` response request `dispatch`. Use the
   ordinary event header with PANE, THREAD and KEY set to that job's
   pane, thread and TOKEN. Set unused fields to zero. The reply is
   `packet N` and a newline followed by exactly N bytes. Zero means
   no authority. Otherwise forward those bytes unchanged to
   [watch](../watch/README.md#bound-releases) with the final `bound`
   argument. A second dispatch or a reopened window returns zero.
   A stop before dispatch also returns zero. Resolve that release to
   recover its text. After dispatch use the watch cancellation pipe.
4. On `started`, an interrupted pipe, a failed launch or a reopened
   phase 4, request `probe` using the same header fields. Send the
   entire nonempty packet to `store DIR send-resolve THREAD` and
   close stdin. This is a **decision**, not a polling operation. If
   acceptance has not committed, resolution permanently closes the
   ticket against any later launch. Do not race it against an intended
   start unless willing to cancel that start.
5. Require exit zero and exactly 160 reply bytes. Keep the original
   PANE, THREAD and TOKEN. For a watcher that reported `started`, append
   the complete start line including its newline to the reply and send
   `settle-watch`. The controller checks the dispatch, decimal thread,
   turn, mode flag syntax and receipt together. Only expose the turn from
   the store receipt after the controller replies `active`. A mismatch
   or sealed absence returns `disagree` and leaves the release pending.
   Without a live watcher, send the unchanged reply to `settle-lost`.
   A fresh acceptance returns `interrupted`. The controller records the
   accepted predecessor and pauses the queue before replying. Keep
   `settle` for manual clients that track completion themselves.
   A live acceptance returns `active`. After `settle-watch`, forward the
   watcher's 45-byte `P3D1` record on exit zero to `finish-watch` with
   the same PANE, THREAD and TOKEN. The controller matches the accepted
   turn and applies the result before replying `idle`, `failed` or
   `stopped`. Only `idle` can advance a queue. A mismatched record leaves
   the job active. Use `interrupted` on loss of the watcher or its proof.
   A lost watcher may leave a running turn. Inspect the store
   and use its explicit recovery protocol after the thread lock clears.
   Reopening the controller before settlement returns `reconciled`
   for acceptance and leaves siblings paused. Sealed absence returns
   `recovered` and preserves newer typing.
6. Any failure to obtain or validate the decision leaves the release
   uncertain. Keep its private checkpoint. Reopen the same slot after
   a lost settlement reply. Repeat only the probe if the release still
   exists. If it is gone, never reconstruct or redeliver it.

### Authority and limits

[The store extension](ledger.kn) takes the store's exclusive lock. It
replays the log, checks workspace identity and ticket uniqueness and
[recomputes the target](target.kn) from those same tables. The Rust
`DeliveryTarget` digest covers thread, project, resolved profile, project
roots and context revision. The predecessor is BLAKE3 of the turn joined
to the latest user message, if present. Native lean mode adds `/lean`
to the route input so enabling or disabling it also requires review.
The watcher supports the existing Claude, Codex and Grok presets,
one imported root or 1 to 32 native project folders. Reordering even
the additional folders changes the destination. The [OpenCode preset](../watch/README.md#opencode-adapter)
requires one folder, default mode and an explicit offline child.
Executable paths and timeouts
remain trusted host choices. The Rust serialization is reproduced only
in memory for digest compatibility.

A successful start appends a `send_tickets` row in the same KTL1 frame
as the user message, live turn and reply turn. The row includes the
original prompt ID and exact UTF-8 body, even after later edits. An
absence row has prompt zero and empty body and turn. It retains a
digest of the query but no unsent text. Both rows bind workspace,
client, slot, thread, token, random ticket, full route and predecessor.
The composed compactor rewrites this KTB1 table with the other tables.
An older compactor refuses unknown log entries. Use the composed
binary for compaction.

A synced 48-byte `send-count` record holds `SND1`, the 32-byte workspace
hex ID, a little-endian u64 count and CRC32. It is updated after log
sync and before returning a launch or decision. Reopening can advance
a lagging count from a complete transaction. Missing evidence, a count
ahead of the ledger, a suspect log tail, or an inconsistent accepted
turn fails closed. Retain all ticket rows and the count. There is no
pruning policy. Store capacity limits still apply.

The [controller](bridge.kn) frames a 64-byte lowercase BLAKE3 digest
and its input with a little-endian u32 length. Input consists of four
bytes (version 1, dispatch 1 or probe 2, desktop 0 or terminal 1, slot),
u32 body length, u64 thread and token, 32-byte workspace and ticket,
64-byte route and predecessor and the exact body. Integers use little
endian. No predecessor uses 64 zero bytes. A decision is the probe
digest, 32 turn hex bytes or 32 zero bytes for absence, then the digest
of those 96 bytes. The controller verifies the binding and computes
the new predecessor from the accepted turn itself.

These checks assume trusted local pipes and cooperating writers. The
digests detect mixups and corruption. They do not authenticate a hostile
host. A copied or rolled-back workspace, raw table mutation, an external
provider's own retries and a caller bypassing the protocol are outside
the guarantee. At most one launch is authorized per ticket. A crash
after commit can mean no runner started. Recovery never launches one.

### Handoff checks

From P3 baseline `60de101` on x86-64 Linux, run

```sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
export CARGO_TARGET_DIR="$HOME/.cache/p3-agents/core/target"
bin/guard kern/send/check --rust
bin/guard kern/watch/check
bin/guard kern/branch/check
bin/guard cargo test --locked --offline --test workspace -- queued_
bin/guard rustfmt --edition 2024 --check kern/send/targets.rs
bin/guard python3 -B tests/boundaries.py
```

The run used shared Kern master with local changes and compiler SHA-256
`99dbc5536fdf75d0cc43c35cad162ffa94b46676d71447c0218b24b7c4a916fd`.
The 53 desktop and terminal snapshots, five private restart comparisons,
16 watcher outcomes, 25 store comparisons, 69 persistent branch calls
and three Rust queue tests passed. The [Rust oracle](targets.rs) uses
disposable state to call `Store::delivery_target` for all three presets.
It also regenerates 34 [digest vectors](reference/digests.out) from
one byte through 131,288 bytes. Without `--rust`, the send check uses
the frozen vectors and skips the fresh Rust target comparison.

The [Slop BLAKE3 implementation](digest.kn) assigns the block flags
and chunk numbers and reduces adjacent chaining values in place.
It carries an odd leaf to the next level. The [build helper](digest_source.py)
checks whether the target compiler accepts `b3compress` for one block of
at most 64 bytes. If the compiler reports that operation as unknown,
the sender, store, Rewind and sync builds use [portable Metal compression](compress.kn).
Other compiler errors stop the build. Both paths zero-pad partial blocks
and share the same chunk and tree logic. The vectors check short inputs
after a large tree, partial blocks, odd leaf counts and both sides of
the 128 KiB boundary. The private receipt format stays unchanged.

[The handoff suite](handoff.py) verifies the actual KTL1 frame, reopened
tables and private queue. Two watchers compete for one packet. Four
more races pair a launch with a sealing query. Tests change the saved
route, predecessor, token, prompt, workspace and receipt protocol,
switch lean mode, interleave an identical prompt and edit the accepted
message. They cover a full 131072-byte terminal prompt, corrupt and
missing evidence, replay after interrupted compaction, direct compactor
refusal, a blocked count update after commit and a closed decision pipe.
All children use synthetic fixtures. No live service, desktop wiring or
physical power interruption was tested.

## Desktop transport

[delivery.py](../desktop/delivery.py) is an opt-in pipe adapter. No GTK
imports, shortcuts, event sources or executable discovery are required.
A host that does not enable delivery should never construct it. Build
the desktop, session, composed store, watcher and private send controller
as in [desktop/check](../desktop/check). Use the same trusted build
directory for the window and worker.

```python
from delivery import Delivery, Outcome, Phase, editors

# One serialized worker per writable Workspace and its existing Recovery.
delivery = Delivery(scene, recovery, executables=enabled_paths, timeout_ms=60_000)

# Capture this on the UI thread, after Recovery.restore.
editor = editors(window.editors())[window.active - 1]

# Worker calls. Keep the returned Pane per thread.
attached = delivery.attach(editor)
target = delivery.target(editor)
# Only after an explicit user request and with a fresh editor snapshot.
update = delivery.act(editor, attached.pane, "submit")

# UI thread. Never apply a reply to a replacement workspace or window.
if update.change is not None:
    applied = update.change.apply(window)
```

Pass a nonempty mapping from explicitly enabled names (`Claude`, `Codex`,
`Grok`) to absolute paths to trusted executables. There is no default.
Choose a timeout of 1 through 3600000 ms. The default clock returns
monotonic milliseconds. The constructor checks the private session and
the native workspace ID, and opens the bound controller on that exact
private directory, workspace and window slot. Call `delivery.close()`
on the worker before closing Recovery. It asks outstanding watchers to
stop, reaps them and closes the controller. It never restarts delivery.

Use a single worker shared with Recovery. Sequence calls per editor,
including timer and watcher events. Flush pending autosave before a
submit, avoid sending an old autosave snapshot after a delivery change
and schedule autosave for subsequent edits. Do not block GTK waiting for
a child. Keep the original window generation, thread and latest immutable
`Pane` object for each callback. Ignore old generations. Pass the latest
pane object unchanged to `act`. An old object gets `blocked/stale`.
The private slot follows the thread across a layout swap. It need not
equal the current screen position. `detach(pane)` only releases an idle,
empty binding. Four private bindings fit in one window.

[editors](../desktop/delivery_editor.py) decodes the compiled editor
snapshot and verifies the UTF-8 selections. A change addresses one pane
by project, thread, parent, slot, text and selection. Its `apply` returns
false if any changed or the text would exceed the open editor budget.
Keep the visible text in that case. Retain the returned native draft
for review, reattach to inspect a conflict and sync the newest snapshot
before further user actions. A single-editor checkpoint preserves other
editors. The two private files have independent publication points.
A recovery error during Undo still cancels the countdown. Keep the
window open on a failed save and recheck its draft before closing.

### Events and results

`delivery.target(editor)` calls
`store DIR desktop-target THREAD WORKSPACE PROJECT PANE PARENT`.
Under the store lock, SlopLang checks that the editor still names the
same workspace, project and open top-level thread in its saved pane.
The parent must be zero. A stale editor cannot initialize the ticket
ledger. On success the store returns one row with the quoted provider,
quoted route digest and either a quoted predecessor digest or `~`.
The adapter checks the row format and the enabled executable, then
returns a typed `Target`.

`send-target THREAD desktop` still returns its seven-column table and
`send-target THREAD PROVIDER` retains its three columns. The host never
supplies a digest, profile choice, turn ID or prompt for release. Both submit and
release query the destination. The store binds the actual transaction
to the saved route, predecessor, thread, workspace, ticket and prompt.

Each `act(editor, pane, action, *, index=0, text="")` returns an immutable
`Update(outcome, pane, reason, turn, change, reopen)`. Use the outcome and phase
for control flow. The reason is diagnostic. An `Entry` carries exact text
and opaque handles local to the current controller. The `Pane` contains
the draft, job, queue, remaining milliseconds and seconds, version,
retry token, phase, running and stopping flags.

| Host action | Meaning |
| --- | --- |
| `attach(editor)` | Inspect the thread after private restore. A recovered timer becomes a draft or paused row. No launch happens on attach. |
| `sync` | Publish changed editor text. The session remains responsible for selection-only autosaves. |
| `submit` | Start a three second hold or queue a follow-up. Apply a clear only after the private checkpoints succeed. A local command returns `blocked` with reason `local`. |
| `tick`, `now`, `undo` | Schedule ticks only while `Phase.HELD`. Use `left_ms` for the deadline. Send Now releases early. Undo recovers the original text or parks it ahead of newer typing. |
| `poll`, `stop` | Poll while a watcher is starting, accepted or stopping. A stop request keeps polling until the authoritative result arrives. Before launch it cancels the hold. |
| `begin`, `amend`, `withdraw`, `discard`, `earlier`, `later` | Use a zero-based queue index. Begin pauses before showing the editor. Use the new selected index and pass the replacement as `text` to amend. Withdraw requires an empty draft. |
| `pause`, `resume` | Control queue advancement. A successful watch may arm the next held job. Inspect `pane.phase` even on `completed`. A row without a target needs review and withdrawal. |
| `retry` | Explicitly start a fresh hold for an unchanged eligible draft. Never schedule it automatically. |
| `preserve` | Resolve `draft-conflict` by parking the old private draft without a target and keeping current typing. Native `shelve` requires the exact draft and queue versions, an idle pane, eligible text and recovery space. If blocked, retain both copies for manual review. |
| `reconcile` | Resolve an abandoned phase 4 release only. Obtain a store decision before allowing another send. This can seal a ticket and preclude any future launch on it. |

`starting` means one packet was handed off. `accepted` requires both a
watcher announcement and a matching store proof. Refresh the transcript
by the returned turn. Final outcomes are `completed`, `failed` and
`stopped`. A confirmed failure can restore the prompt if the editor is
empty. An accepted turn with lost completion yields `interrupted` and
its turn ID. The native `interrupted` event checks the active token
and pauses the queue. Inspect the store for the actual turn status.
A proven absence returns `recovered`. Missing or contradictory evidence
returns `uncertain`. Preserve the private ticket and inspect it again
after repairing the evidence. Never infer absence from silence, a
timeout, a child exit or an empty editor. A broken controller exchange
in `act` closes the adapter and returns `uncertain` with `reopen=True`.
Other transport calls may raise `OSError`, `ValueError` or
`subprocess.SubprocessError`. Retain the UI draft, close the adapter,
discard handles and reopen the same slot. No exception grants retry
authority.

### Desktop transport checks

From the P3 root on x86-64 Linux, based on `56ec063`, run

```sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
export CARGO_TARGET_DIR="$HOME/.cache/p3-agents/core/target"
source kern/env.sh
bin/guard python3 -B tests/boundaries.py
bin/guard kern/send/check --rust
bin/guard kern/watch/check
bin/guard kern/desktop/check
# Repeat the focused check after the desktop build.
bin/guard bash -ec 'cd kern/desktop; timeout 90s python3 -B delivery_test.py'
```

The integrated run used shared Kern master with local changes and
compiler SHA-256
`d7f5ceee48de117a2c41f475809ccf5f11c9bca2f0e0a5aa5a0c14bd4e8b3996`.
The inventory, 53 Rust send snapshots, five restart comparisons, handoff
races, 16 watcher outcomes and headless desktop suite passed.

The eight [delivery scenarios](../desktop/delivery_test.py) use actual
compiled Workspace, Recovery, queue, watcher, receipt and store tasks.
They cover independent timers and watchers, Undo with overlapping UTF-8
edits, lost focus and selection, a stale clear after more typing, moved
panes, conflicting restart copies, queue amendment, invalid frames,
cancellation and explicit retry. They check changed lean mode, a new
predecessor, stale layout, disabled paths, a foreign recovery session
and a failed private checkpoint. A failed watcher launch seals absence.
A lost acknowledgement survives compaction and restart. Missing evidence
stays uncertain until restored. A lost completion pauses delivery.
A killed controller invalidates old callbacks.

Only synthetic offline children were used. The desktop adapter tests
use the Claude fixture protocol. The native handoff suite covers all
four profiles. The adapter accepts top-level text sends only, up to
131072 UTF-8 bytes per prompt and 262144 bytes across visible editors.
The host still owns GTK wiring, event scheduling, conflict presentation,
storage of opt-in settings, transcript refresh and inspection of interrupted
turns. There is no live provider or GUI verification.

## Native desktop queue

The standalone window opens the durable controller in `bound-panel`
mode. It uses `inspect` at startup to read an existing queue without
allocating a binding. During an accepted turn, `queue-text+` takes the
current token and UTF-8 text followed by the route and predecessor
digests. Only a committed enqueue authorizes clearing the matching
composer. `park-hold` returns a follow-up to a paused queue. Withdrawal
copies the row into an empty composer and checkpoints it before issuing
a versioned discard. An interrupted withdrawal can leave both copies.
