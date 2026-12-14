# Local text sends

[controller.kn](controller.kn) runs on two pipes, one child per window and
workspace. The desktop supplies events and a monotonic clock. It can keep
editing while a send is held, inspect the queue, undo a send and reject a
stale timer without opening the store. The child has no file, network,
worker or provider capability.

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
  decimals. N is zero except for `edit` and `amend`. Send UTF-8 as is,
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

Only `view` adds rows. Read the composer, job and COUNT queue entries in
order. Each row has a header `ROUTE AFTER N` followed by N raw bytes.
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
allows handoff. The future store transaction must still verify the full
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

This is a volatile text controller. The host owns real clock scheduling,
focus, visibility and quit policy, selection, checkpoint I/O and error
messages. Gate the pane before a modal or quit can prevent a send.
At restart restore private text only, with no inherited timer, worker
identity or permission to release. Queue persistence and import, rich
text, attachments, quotes, organizer workflows, desktop wiring and
atomic turn acceptance remain outside this layer. No real provider,
store operation, GUI or other platform was exercised by the send suite.
