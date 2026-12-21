# Watched turns

[watch.kn](watch.kn) connects the native [store](../store/README.md#text-turns),
[runner](../provider/README.md) and [receipt reducer](../provider/README.md#reply-receipt).
It runs one text request for a saved top-level conversation. The caller
chooses the executable and harness explicitly. There is no profile
discovery, automatic launch on startup or automatic retry.

The AArch64 replay uses `bin/guard kern/watch/check --arm` with the
cross compiler and `qemu-aarch64-static`. It builds the store, preview
decoder, watcher, provider runner and receipt reducer for Linux AArch64.
The fixtures and the test driver run on the host.

## Run the offline comparison

```sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
bin/guard kern/watch/check
```

The check builds four native programs in a disposable directory, installs
a synthetic project identity in a copy of the imported Rust tables and
runs fake Claude, Codex, Grok and OpenCode children. No personal data
or credentials are needed. [The comparison](compare.py) checks the actual prompt, work
duration, mode and turn joins. It projects the resulting tables onto the
16 [original Rust outcomes](../provider/reference/receipt) and 12 stock
[OpenCode turns](../provider/reference/opencode/turns), then compacts and
reopens them. The store also checks the standalone model override.
The watcher tests cover cancellation with a descendant, a closed output
reader, a competing watcher, a changed launch setting, a late callback,
a missing executable, timeout and pipe pressure.

## Desktop pipe

Build with `bin/guard kern/watch/build.sh /absolute/output`. Keep the
four binaries together in a trusted directory. Invoke

```text
watch BIN_DIR STORE_DIR THREAD PROVIDER EXECUTABLE TIMEOUT_MS
```

Use absolute paths for the binary directory, store and provider executable.
THREAD is positive. PROVIDER is Claude, Codex, Grok or OpenCode and
must still match the saved profile. TIMEOUT_MS is 1 through 3600000. The provider clears
the environment. Grok interactive review is disabled in this path.

1. Write the four-byte little-endian prompt length followed by exactly
   that many UTF-8 bytes. The maximum including history is 131072 bytes.
   Close stdin for a non-cancellable run. To keep cancellation available,
   keep the writer open and send one byte to request a stop.
2. Read stdout concurrently. A line `started THREAD TURN LEAN` follows
   successful publication of the prompt. TURN is the 32-byte lowercase
   hexadecimal store turn ID. LEAN is 0 or 1. A disconnected reader
   before this acknowledgement stops the saved turn without launching.
3. Read the remaining two lines as the store's `thread turn reply status`
   table. Accept them only on exit 0 with matching thread and turn IDs.
   A committed failure or stop is a successful store operation. Inspect
   the status. On a nonzero exit, reopen the store before deciding what
   happened. A lost acknowledgement cannot prove that no write occurred.

The watcher opens an existing thread lock without creating it. On the
first launch for a thread, it calls `store DIR watch-lock THREAD` with
no prompt. The store checks [workspace compatibility](../store/README.md#opening-an-existing-workspace)
under its exclusive lock before creating the thread lock. The watcher
then takes the thread lock without waiting and keeps it from before
`watch-start` until exit. The store checks the version again at start
and finish. If an upgrade prevents saving a reply, inspect the saved
turn with a compatible client before deciding how to recover it.
The [store extension](../branch/watch_start.kn) returns the saved turn
and [launch record](../provider/launch_wire.kn) from one transaction.
The watcher keeps that turn, its provider, its lean bit and its output
pipes together. It measures runner time with the monotonic clock and
supplies the receipt only to the original turn. The ordinary store checks
the result under its own write lock. A failed start of the runner or an
unusable transcript saves a generic failure. A rejected finish leaves
the store authoritative. The private exchange never writes raw provider
output, prompt text or search terms to a named temporary file.

## Reviewed retry files

The [terminal](../terminal/README.md#retry-with-archived-files) uses
`store DIR send-files THREAD PROVIDER` with the 96-byte receipt on
stdin. The result has the usual workspace, route and predecessor.
The route includes the exact reviewed receipt. A text ticket cannot
authorize a file release, and a file ticket cannot fall back to text.

Use `bound-files` in place of `bound` and append the absolute staging
directory after any preview and review options. The
[terminal adapter](../terminal/staging.kn) owns a fresh mode 0700
directory under `/var/tmp` with prefix `p3-files-`. It removes the
directory after the watcher exits. The watcher calls
`store DIR watch-files THREAD PROVIDER DIRECTORY`. This requires a
terminal release packet. The [store](../send/archive_store.kn) checks
the receipt, source bytes, target and predecessor under the write lock.
It creates `file-N.EXT` with mode 0600 and exclusive creation. The
archived names appear in the manifest only. The new attachment rows,
prompt, live turn and acceptance ticket commit together. The same
launch record then carries the paths to the provider.

The runner supplies the JSON list in `OMARCHYCODE_ATTACHMENTS` and
appends it to the prompt as untrusted data. Codex also gets four
supported image types as local images. OpenCode gets one file argument
per entry. Paths stay out of the saved user prompt and catalog. A
provider can still echo a path in its reply.

The directory owner must clean up on a refused release too. A stop
during staging can leave a partial set of files. A forced exit of the
POSIX adapter can leave its private directory on disk. Check that
the watcher has stopped before removing a known leftover. The
adapter never scans or removes directories belonging to other turns.

### Add files to a retry

The terminal uses `send-picked` and `watch-picked` for a retry with
additions or exclusions. Ordinary selections keep ten columns. With
additions, each row also carries the 96-byte `retry` receipt. When any
saved files are omitted, an `omit` column follows. It contains 100 ASCII
digits in original order. A 1 omits that file and a 0 includes it.
Positions beyond the archive must be zero. All rows must agree. With
exclusions alone, the table holds one row with columns
`thread workspace project slot retry omit`. Restoring all originals
without additions removes the private table.

With all originals included, the digest covers `retry-additions-v1`,
the receipt and the ordinary digest of the additions. With exclusions it
covers `retry-choice-v1`, the 100 digits, the receipt and the digest of
the additions (64 NUL bytes if absent). The store verifies the entire
original archive under the same lock before filtering. It stages the
included originals in order, followed by additions. The prompt, files
and ticket commit together. The original rows remain intact. Duplicate
basenames have separate numbered paths.

Only a verified selection that excludes all originals and has no
additions produces a version 2 store launch record. The watcher accepts
this record only in `bound-picked` mode with zero files and no trailing
data. It passes the usual version 1 launch to the provider. Every other
file launch still requires at least one file.

Changed or consumed receipts block release. Stale additions can be
removed locally. The combined selection cannot be queued or accepted
as a standalone list. Both groups count toward the 100-file and
16 MiB limits. The transaction also needs space for its metadata.

## Newly selected files

`store DIR pick-root THREAD PROJECT SLOT WORKSPACE` returns the
working folder for relative paths. `pick-files` uses the same scope
and reads the previous private KTB1 image and a change on stdin.
The offline editor calls `store DIR pick-local THREAD PROJECT SLOT WORKSPACE PRIVATE`
while holding the private slot. The input is a little-endian u32 operation,
the 64-byte digest and either a UTF-8 path, a 96-byte retry receipt or an
empty body. Relative paths use the same project and thread checks as
`pick-root`. The [native store](../send/picked.kn) opens only regular
files, compares the path and descriptor before and after reading and
checks the prior selection again before publication. It writes a
private temporary file, syncs it, renames it and syncs the directory.
The result contains only review metadata. The private directory must
be owner-only and outside the workspace. Use a trusted parent.

The `pick-files` request starts with three little-endian u32 fields for the old
image length, basename length and operation. The previously displayed
64-byte digest follows, then the old image. An empty selection uses
zero bytes for the image and 64 NUL bytes for the digest.

| Operation | Remaining input |
| --- | --- |
| 0 | Basename and file data for an addition, or empty for a list query |
| 1 through 100 | Empty. Remove that one-based addition. |
| 101 through 200 | Current 96-byte receipt. Toggle original 1 through 100. |
| 201 or 202 | Current receipt. Omit or restore all originals, respectively. |
| 203 | Empty. Clear stale exclusions once all additions are gone. |

Only additions have a basename. A response begins with u32 addition count, metadata length including
the header, and a flag indicating a previously accepted source token.
Next come 64 digest bytes and one row per file. A row has u32 name
length, MIME length and file size followed by the name and MIME text.
For a retry, the receipt follows the rows once, then the 100 digits
if any files were excluded. Both are inside the metadata length.
A response with no additions and some exclusions has 272 metadata
bytes, compared with 76 for no private selection. Changes append the
replacement KTB1 image when one is needed. Listing never returns file
bodies.

`store DIR pick-list THREAD PROJECT SLOT WORKSPACE` accepts the raw
private KTB1 table on stdin. The host passes an open descriptor,
checks it again after the read and uses the same list response as
`pick-files`. A consumed or mismatched retry receipt sets the stale
flag. The terminal can still show the additions for removal. The
[queue reader](#review-queued-files) rejects retry additions and exclusions.

### Stage a reviewed selection

`store DIR pick-dispatch THREAD PROVIDER PROJECT COUNT PRIVATE WORKSPACE STAGE`
takes the slot byte and 64 lowercase selection digest bytes on stdin.
A count of zero selects the direct draft, including retry choices. A
positive count selects the queued copy with that digest and must match
its file count. The store validates scope, provider, contents, retry
state and prior publication while resolving the route and predecessor.

For the initial check, pass `-` for STAGE. At release pass the fresh
watcher directory. The store creates `picked.ktb` there exclusively
with mode 0600 using the same image it reviewed. It checks the source
identity again after writing. The adapter discards the directory on
a failed check or refused queue transition. A forced exit can leave
the temporary copy on disk.

The reply is the route and predecessor from `send-picked`. When staging
a direct draft, 64 lowercase hex bytes precede that reply. They cover
the complete table, including retry metadata. The fingerprint hashes
the little-endian 64-bit table length followed by the hex BLAKE3 digest
of each successive 128 KiB piece, including a final short piece.

Only after an active acknowledgement does the terminal pass that
fingerprint to `store DIR pick-consume THREAD PROJECT SLOT WORKSPACE PRIVATE`
on stdin. The store checks the fingerprint and rechecks file identity
and bytes before unlinking. A newer selection stays in place. The
fingerprint lives only in the active adapter. A restarted adapter
keeps the draft when it has no acknowledgement for this release.

The in-memory commands `send-picked THREAD PROVIDER` and
`send-picked THREAD PROVIDER PROJECT COUNT` still accept the slot byte,
selection digest and full table on stdin for direct and queued callers.

The watcher uses `bound-picked` with
the same private staging directory argument as `bound-files`.
`watch-picked` checks the staged `picked.ktb` under the store lock
against the ticket, workspace, scope and published source tokens.
Metal checks the private file against the opened descriptor before and
after reading. Immediately before removal it rechecks the file identity
and bytes. A detected replacement stops the transaction and leaves the
replacement in place. The final check and unlink are separate operations
inside the private watcher directory. The transaction then
stores the individual copies alongside the prompt and ticket as
described above. A text ticket, archived retry ticket or second
release cannot authorize this path. The private editor file remains
separate until the terminal verifies acceptance.

### Send a selection from a desktop pane

`desktop-pick-local THREAD PROJECT SLOT WORKSPACE PRIVATE PANE` uses
the `pick-local` header and metadata reply. An addition supplies up to
100 absolute UTF-8 paths separated by NUL bytes with no trailing NUL.
The store installs the batch in one replacement after all files pass
validation. Desktop selections use a separate `.desktop.` filename.
`PANE` is the one-based order shown by `desktop-target`.

`desktop-pick-dispatch THREAD PROVIDER PROJECT COUNT PRIVATE WORKSPACE STAGE PANE`
takes the slot byte and the 64-byte selection digest. A positive count
must match the reviewed files. Zero checks just the digest for the file
list. Set `STAGE` to `-` for the route and predecessor line alone
(69 or 134 bytes). Staging adds a 64-byte fingerprint before the line.
The route binds both the visible order and saved pane position. The
watcher checks them again when accepting a desktop ticket through
`host-picked desktop STAGE` or `bound-picked desktop STAGE`.

After acceptance pass the fingerprint to
`desktop-pick-consume THREAD PROJECT SLOT WORKSPACE PRIVATE PANE` on
stdin. A changed draft survives a delayed acknowledgement. The offline
[desktop send check](../send/desktop_pick_test.py) exercises these commands
with the durable controller, watcher and a local echo provider.

### Review queued files

The [renderer](../terminal/picked_io.kn) runs
`store DIR pick-queue-view THREAD PROJECT SLOT WORKSPACE PRIVATE`.
It writes the selected digest as 64 lowercase hex bytes followed by
one count byte on stdin. The store checks the claim before deriving
the filename in the private directory. It verifies owner, permissions,
link count and file identity while reading at most 16 MiB.

The store rejects mismatched workspace, thread, project, slot, digest
or count, retry additions and files already published. Only the list
header and metadata go back to the renderer. The renderer checks the
digest and compares the path identity before launch and after successful
child exit. A missing or changed file hides the list. Review cannot
publish a ticket. Release checks the files again.

The older `store DIR pick-review THREAD PROJECT SLOT WORKSPACE [CLAIM_FD]`
takes a private KTB1 image on stdin. Older renderers use the Python
adapter to supply the open image and a separate claim pipe. The form
without a claim remains available for independent inspection.

### Transfer queued files

The terminal holds the editor slot across the transfer. Slop opens the
private directory once per command and derives both names from the
workspace, slot, thread and selection. File contents stay in the store
process during enqueue, withdrawal, recovery and retirement.

`store DIR pick-enqueue THREAD PROVIDER PROJECT COUNT PRIVATE WORKSPACE`
takes the slot byte and 64 lowercase digest bytes on stdin. It verifies
the draft and destination, saves the queued copy and returns the same
route and predecessor as `send-picked`. The controller can then save
the queue reference.

`store DIR pick-queue THREAD PROJECT SLOT WORKSPACE PRIVATE ACTION`
uses the following actions. Only `scan` and `withdraw` return data.

| Action | Input | Effect |
| --- | --- | --- |
| `restore` | Digest and one count byte | Create a draft only if absent, before withdrawal. |
| `withdraw` | Digest and one count byte | Return `occupied` for an existing draft or `ready` after restoring and syncing the queued copy. |
| `draft`, `queue` | Digest | Keep the named owner after the checkpoint decision. Remove the other copy only if both agree. |
| `recover` | Up to nine concatenated digests | Keep the queued copy if the recovered queue or job owns the draft digest. Otherwise keep the draft. |
| `scan` | Up to nine owned digests | Return at most eight unowned digests from the first 4,096 directory entries. |
| `retire` | Digest | Verify the accepted turn before deleting the queued copy. |

The terminal changes the queue checkpoint only after receiving `ready`.
Metal checks the draft name relative to the open private directory.
An occupied withdrawal or recovery without a draft can return before
taking the workspace lock. All changes still require the locked scope
and selection checks.

The scan skips dot entries, filters names by workspace, slot and thread,
and omits digests held by the queue or current job. It returns the
remaining 64-byte digests concatenated without delimiters. Listing runs
without the workspace lock and cannot authorize deletion. Each retirement
independently verifies the saved turn under the lock.

### Interrupted queue cleanup

`store DIR pick-saved THREAD PROJECT SLOT WORKSPACE` reads one private
KTB1 image from stdin. On success it returns only the 64-byte lowercase
selection digest. This diagnostic command leaves all files alone.
The terminal uses `pick-queue` with `retire` to check the same evidence,
match the filename digest and recheck the private file before removal.

Under a shared lock the [native reader](../send/picked.kn) checks every
source token, filename, media type, size and byte in order against one
saved user message. It requires a unique terminal ticket in this slot,
reconstructs its query binding, and checks the turn and message records.
Missing, divergent or ambiguous evidence prevents cleanup. The receipt
query cannot create a ticket, repair a decision count or launch a turn.
The weaker check for any previously sent token still blocks duplicate
sends. It cannot authorize cleanup.

## Local project folders

A [native project](../projects/README.md) contributes 1 to 32 ordered
directories. The store checks every saved identity before committing
the turn. The first folder sets the working directory. The provider
receives the full list via `OMARCHYCODE_ROOTS` and a prompt prefix
when there is more than one folder. That prefix stays out of saved
prompt text. The encoded list including brackets may use up to 131053
bytes. Imported projects still need a single supported directory.
The path checks do not lock out subsequent filesystem changes.

## Bound releases

For private queued or delayed text append `bound` to the watch command.
Use the [controller handshake](../send/README.md#bound-watcher). Feed its
entire dispatch packet in place of the usual length and prompt. Keep
the same cancellation and output pipes. The watcher calls the composed
store's `watch-release` variant of `watch-start`. Both use the same
`begin_turn` transaction and launch record. Only a newly committed
release can produce a launch record. A duplicate, stale target or sealed
absence fails before the runner. Resolve any uncertain start through the
store and pass the resulting receipt back to the controller. Never
fall back to an unbound invocation for the same job.

### Host completion

The desktop and terminal use `host`, `host-files` and `host-picked` for
the corresponding bound modes. The start line, input ticket, preview
and review channels stay the same. In every mode the watcher checks
the store's exact table header, thread and turn, a positive signed
64-bit reply ID in canonical decimal and one known status. An invalid
acknowledgement can follow a successful commit. Reopen the store before
deciding what happened.

In host modes a 45-byte packet replaces the final table. It carries
`P3D1`, the little-endian 64-bit thread ID, the announced 32 ASCII turn
bytes and one status byte (1 idle, 2 failed, 3 stopped). Accept only
one complete matching packet on exit zero. Update the watcher and host
together. The original bound modes still return the table.

## OpenCode adapter

The offline preset uses exactly `OpenCode` in the thread, target and watch
command, `opencode` in the runner and usage rows, and harness 4 in receipt
version 1. The host must opt in with an absolute path to a trusted
synthetic executable. Never look up a command in PATH or launch one
from profile metadata. The caller controls the executable outside the
route digest. The cleared child environment does not isolate a live CLI.

```text
watch BIN_DIR STORE_DIR THREAD OpenCode FIXTURE_PATH TIMEOUT_MS bound preview
```

* Capture `send-target THREAD desktop` for the original pane or
  `send-target THREAD OpenCode` for an explicit thread. Keep the original
  workspace, route and predecessor through release. After any refusal
  resolve the original ticket. Never rewrite the route for a pending send.
* The built-in or configured stock profile must be enabled with command
  `opencode`, sole argument `run`, and absent home, usage file and account.
  The project must have exactly one registered folder with a matching
  identity. No thread folder, model, effort, tier or lean mode. Files
  require the explicit reviewed route above.
  The watcher passes the prompt with history on stdin. The root is the
  working directory and sole entry in `OMARCHYCODE_ROOTS`. The thread ID
  goes in `OMARCHYCODE_THREAD`.
  The child sees `run --format json`. No approvals or review channel.
* Require `started THREAD TURN 0` and a matching accepted ticket before
  showing preview. Omit `preview` for ordinary bound delivery. Use the
  same one-byte stop and authoritative final table as above. Ignore
  previews after cancellation, rebinding or failure. Reopen the saved
  reply for final text. A missing acknowledgement needs a probe, even
  when the watcher never returned a launch record.
* Keep the preset disabled in the host until its explicit executable
  mapping, target parser and result checks all support this name.
  Removing the mapping disables new sends. Preserve unresolved tickets
  and recover abandoned turns under the existing lock protocol.

Run `bin/guard kern/send/check --rust` for the independent Rust destination
hashes and [bound recovery cases](../send/opencode.py). The native suite
does not launch the desktop, terminal or a real provider.

## Live assistant preview

The [writable desktop](../desktop/README.md#in-progress-assistant-text) enables this channel for explicitly configured delivery. A transcript refresh checks the current thread, turn and ticket again before replaying any cached text in the new renderer.

For the [delivery worker](../desktop/delivery.py), pass `preview=True`
to `Delivery` to opt in. Keep polling as usual. After the watcher and
`send-resolve` agree on a turn and the controller accepts it, a subsequent
`ACCEPTED` poll can carry `Update.preview`. A string replaces the preview
for that exact `(update.pane.thread, update.turn)` pair. It is the full
prefix so far, including newlines. Render it as plain, untrusted text.
`None` means no new text. A fast turn may finish without a preview.

Clear the preview on stop, loss of the active binding, interruption or
any terminal outcome. Read the saved reply from the store even when the
preview looks complete. A provider can replace a draft, fail after writing
it or stop without a reply. Never send a preview to the editor, recovery,
queue or receipt reducer. Leaving out the option restores ordinary delivery.

The worker runs `watch BIN_DIR STORE_DIR THREAD PROVIDER EXECUTABLE TIMEOUT_MS host preview`
with a fresh, private, nonblocking pipe on stderr. Keep stdin and stdout
exactly as for `host`. The watcher writes `P3P1` followed by the same 32
ASCII bytes of TURN it announced on stdout. Only the native runner then
inherits this pipe. The provider executable has separate stderr handling.
The runner writes records of two little-endian u32 fields (contiguous byte
offset from zero, byte length) followed by 1 to 4088 complete UTF-8 bytes.
Only assistant text deltas qualify. No labels, synthetic tool separators,
review messages or final answers are copied into this stream.

The first unwritable poll or write error ends the prefix. Each record
fits in one atomic pipe write. P3P1 and P3P2 allow 65536 text bytes or 512 records,
whichever comes first. The [reader](../desktop/delivery_preview.py) reads
at most 16 KiB per poll. The [native decoder](preview.kn) buffers partial
records and checks the binding, UTF-8, frame offsets and limits. A wrong
binding, malformed data, EOF or decoder failure stops further input on
that preview. The provider receives no acknowledgement or retry.
The desktop can replay previously validated data locally. If pipe creation fails, the worker uses ordinary bound
delivery. Run `bin/guard kern/provider/check` for trace and limit comparisons
and `bin/guard kern/desktop/check` for the offline two-pane, split UTF-8,
closed reader, pipe pressure, stop and failure cases.

### Shared preview decoder

The desktop and terminal build `preview-wire` alongside the watcher.
The host starts one decoder on the first nonempty read and closes it
with the preview. The decoder only uses standard input and output.
A request consists of a little-endian u32 chunk size, u32 mode, 32 ASCII
turn bytes and the chunk. Modes 0 and 1 serve
direct delivery callers, 2 and 3 serve the terminal, and 8 and 9 serve
the compact renderer. Mode 11 selects the P3P3 desktop stream. Adding 16 to a renderer mode requests a full
replay and permits a zero-byte chunk. A turn or base mode change
retires the decoder even if the first watcher header is incomplete.

In modes 0 through 3 each successful poll returns four little-endian u32
values followed by the text and batch bytes. The values are text length,
batch length, cumulative assistant byte count and assistant frame count.
A direct caller gets the cumulative UTF-8 prefix when new text arrives
and a separate tool batch. The terminal gets a batch of complete ordered frames with
a four-byte cursor when there is new data. The cursor excludes skipped
tool frames. Each stream admits at most 8,192 tool frames and forwards
at most the first 512 KiB of whole tool frames. Text can still advance
after the tool byte limit.

Renderer modes use the first word as a stop flag. The remaining words
give batch length, cumulative text bytes and cumulative text frames.
A nonempty batch is the body of [event 106](../desktop/README.md#in-progress-assistant-text).
It contains only new data unless replay was requested. A malformed poll
closes the input reader and preserves the last valid snapshot in the
decoder. Only empty replay requests remain valid in that state. Closing
the watch releases the decoder and its snapshot.

[The replay tests](../desktop/preview_wire_test.py) compare cumulative,
ordered and renderer output. They also check split headers, malformed
batches, decoder loss, [request modes](mode.spec.kn) and [extent laws](extent.laws.kn).
A poll can leave at most 4,095 bytes of a partial record. No complete
record from a malformed poll reaches the host.

The desktop requests `host desktop`. The watcher writes `P3P3` and
the turn, then uses the same frame layout as P3P2 with offset 2097152
reserved for tools. The [desktop bounds](desktop.laws.kn) allow 2 MiB
of text even when every byte arrives separately. Offset 65536 can
start a text frame. After classification the decoder rewrites the tool
marker to 65536 for the renderer's existing validator. Text and tools
occupy distinct ranges in the renderer batch.

## Live tool activity

Use `bound activity` in place of `bound preview` to opt in. The watcher
sends `P3P2` plus the committed turn, then interleaves text frames with
tool records. Offset 65536 identifies a tool. Its payload is a 24-byte
little-endian header (`u32 ordinal, u32 state, i64 ms, u32 title_bytes,
u32 detail_bytes`), then both UTF-8 labels. Each label is at most 1024
bytes and 256 scalars. The states in order from 1 are running, completed,
failed, declined and interrupted. Unknown time is -1. The first event
for each call assigns a one-based ordinal. An observed start can have
one terminal update. Calls can finish out of order.

This channel carries the runner's display labels only. It cannot request
or grant permission. With optional `review MS` the watcher routes the
separate Grok control messages as before. A blocked pipe can cut off the
preview. Once the activity channel opens, the [timed receipt](../provider/README.md#timed-activity)
remains independent of the reader. If the channel cannot open the launch
continues with the original untimed format.

## Bound Grok review

The [GTK review control](../desktop/README.md#grok-permission-requests)
uses this interface only with explicit `--review-grok` and a configured
Grok executable. It keeps the ordinary 60-second turn deadline.

The [worker](../desktop/delivery.py) accepts `review_ms=120_000` for
explicit review. The default `None` keeps the closed policy. Positive
integer waits through 120000 ms apply only to Grok. The overall turn
deadline still wins. The independent `preview=True` option works in
either mode. These are local pipe interfaces tested with synthetic peers.

### Desktop adoption

Keep all calls on the serialized delivery worker. Poll normally until
the watcher, store proof and controller agree on the accepted turn.
`Update.review` is the current [Review](../desktop/delivery_review.py)
object or `None`. An active review repeats on polls, unlike a preview
update. Present only the exact current object for the active pane,
thread and turn. Use its `expires_ns` with `time.monotonic_ns()`. Show
the complete `description` as untrusted plain text, including line breaks.
Keep the action labels separate. Never interpret suggested choices,
links, markup, assistant text or typed prompts as a decision.

Pass the original object back with the latest pane on an explicit user
action. For example, the worker can handle a deny button with

```python
from delivery import Decision, DecisionResult

result = delivery.decide(current.pane, displayed_review, Decision.DENY)
```

Use `Decision.ALLOW_ONCE` only for a distinct, explicit allow-once action.
Never substitute the latest ticket for the one the user saw. Copies,
stale panes and strings are rejected. `DecisionResult.SENT` means a
single write succeeded. Only a subsequent stored reply determines the
turn result. `STALE`, `EXPIRED`, `INVALID`, `BLOCKED` and `CLOSED` grant
nothing. Never retry a choice. A blocked write consumes the local action
and leaves the runner to refuse at expiry. Keep polling. Dismiss the
old control on action, expiry, clear, stop, lost binding or completion.
Never persist, log or restore tickets or descriptions. The existing
`stop` action still cancels the turn. A deny lets the child continue.

### Native pipe

Append `bound review MS` or `bound preview review MS` to a Grok watch.
Use the normal dispatch packet and keep the input pipe private and open.
The watcher supplies the committed turn and wait to the runner. Between
the unchanged started line and terminal table, consume complete binary
records with little-endian header `<4sIqq32s32s` (88 bytes).

| Field | Meaning |
| --- | --- |
| Magic | ASCII `P3R1` |
| Length | 1 to 8192 UTF-8 bytes following the header, or zero to clear |
| Thread | Positive accepted thread ID |
| Expiry | Absolute monotonic nanoseconds, bounded by the turn deadline |
| Turn, ticket | Two lowercase 32-byte hex IDs |

Match both IDs, thread and expiry on clear. The worker rejects duplicate
offers within the watch and bounds ticket history by the native Grok event
limit. The [runner's decision format](../provider/README.md#desktop-api-for-grok-review)
is unchanged. Write a single 73-byte decision or a one-byte `!` to stop.
The runner rechecks the binding and deadline. Stale choices cannot consume
a different offer. EOF denies an unanswered request and disables further
review. Malformed or truncated choices fail the turn.

Drain stdout throughout the turn. A lost reader or a review record stalled
for one second closes the runner's control input. The watcher still tries
to save the outcome and exits unsuccessfully if it cannot confirm delivery.
Reopen the store after a lost acknowledgement. There is no review replay.
In combined mode the watcher separates native review records from the
runner's length-framed previews and forwards only the latter to the private
preview pipe. A closed preview reader cannot approve, cancel or hide a
review. The receipt trace stays separate throughout.

## Limits

The runner and reducer retain their individual limits. The watcher drains
the private trace while the runner works, up to 64 MiB for reduction.
The next stage must finish within 15 seconds. The runner gets ten extra
seconds for cleanup. Deadline enforcement starts after the host supplies
the prompt. Hard termination can leave a saved running turn requiring
explicit recovery. No power-loss or process-tree guarantee applies after
a forced kill of the watcher itself. File delivery requires an explicit
reviewed terminal route. Model overrides, custom profiles and the
desktop send button remain outside this command.
