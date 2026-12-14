# Watched text turns

[watch.kn](watch.kn) connects the native [store](../store/README.md#text-turns),
[runner](../provider/README.md) and [receipt reducer](../provider/README.md#reply-receipt).
It runs one text request for a saved top-level conversation. The caller
chooses the executable and harness explicitly. There is no profile
discovery, automatic launch on startup or automatic retry.

## Run the offline comparison

```sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
bin/guard kern/watch/check
```

The check builds four native programs in a disposable directory, installs
a synthetic project identity in a copy of the imported Rust tables and
runs fake Claude, Codex and Grok children. No personal data or credentials
are needed. [The comparison](compare.py) checks the actual prompt, work
duration, mode and turn joins. It projects the resulting tables onto the
16 [frozen Rust outcomes](../provider/reference/receipt), then compacts
and reopens them. It exercises cancellation with a descendant, a closed
output reader, a competing watcher, a changed launch setting, a late
callback, a missing executable, timeout and pipe pressure.

## Desktop pipe

Build with `bin/guard kern/watch/build.sh /absolute/output`. Keep the
four binaries together in a trusted directory. Invoke

```text
watch BIN_DIR STORE_DIR THREAD PROVIDER EXECUTABLE TIMEOUT_MS
```

Use absolute paths for the binary directory, store and provider executable.
THREAD is positive. PROVIDER is Claude, Codex or Grok and must still match
the saved profile. TIMEOUT_MS is 1 through 3600000. The provider clears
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

The watcher holds the thread lock from before `watch-start` until exit.
The [store extension](../branch/watch_start.kn) returns the saved turn
and [launch record](../provider/launch_wire.kn) from one transaction.
The watcher keeps that turn, its provider, its lean bit and its output
pipes together. It measures runner time with the monotonic clock and
supplies the receipt only to the original turn. The ordinary store checks
the result under its own write lock. A failed start of the runner or an
unusable transcript saves a generic failure. A rejected finish leaves
the store authoritative. The private exchange never writes raw provider
output, prompt text or search terms to a named temporary file.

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

The worker runs `watch BIN_DIR STORE_DIR THREAD PROVIDER EXECUTABLE TIMEOUT_MS bound preview`
with a fresh, private, nonblocking pipe on stderr. Keep stdin and stdout
exactly as for `bound`. The watcher writes `P3P1` followed by the same 32
ASCII bytes of TURN it announced on stdout. Only the native runner then
inherits this pipe. The provider executable has separate stderr handling.
The runner writes records of two little-endian u32 fields (contiguous byte
offset from zero, byte length) followed by 1 to 4088 complete UTF-8 bytes.
Only assistant text deltas qualify. No labels, synthetic tool separators,
review messages or final answers are copied into this stream.

The first unwritable poll or write error ends the prefix. Each record
fits in one atomic pipe write. The cap is 65536 text bytes or 512 records,
whichever comes first. The [reader](../desktop/delivery_preview.py) reads
at most 16 KiB per poll, buffers partial records and drops the channel on
wrong binding, malformed data or EOF. No preview acknowledgement, replay
or retry exists. If pipe creation fails, the worker uses ordinary bound
delivery. Run `bin/guard kern/provider/check` for trace and limit comparisons
and `bin/guard kern/desktop/check` for the offline two-pane, split UTF-8,
closed reader, pipe pressure, stop and failure cases.

## Limits

The runner and reducer retain their individual limits. The watcher drains
the private trace while the runner works, up to 64 MiB for reduction.
The next stage must finish within 15 seconds. The runner gets ten extra
seconds for cleanup. Deadline enforcement starts after the host supplies
the prompt. Hard termination can leave a saved running turn requiring
explicit recovery. No power-loss or process-tree guarantee applies after
a forced kill of the watcher itself. This command does not implement
attachments, model overrides, custom profiles or the desktop send button.
