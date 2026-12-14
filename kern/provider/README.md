# Provider runs in Kern

Run `bin/guard kern/provider/check` from the repository root on x86-64 Linux.
The check builds `provider.kn` with `--include kern/provider --io --spawn`
and compares stdout, stderr and status against 42 frozen Rust traces.
Eight additional launch checks reject unknown protocols, relative paths,
invalid timeouts, non-UTF-8 prompts and missing executables or directories.
Only the synthetic child runs.
It needs Python 3 at `/usr/bin/python3`. The child has an empty environment
and runs in a fresh directory under `/var/tmp`. No accounts are needed.

## Reference

The ignored Rust test in `src/provider/kern_reference.rs` calls
`provider::execute` and applies `work::Log::record` as in `src/run.rs`.
The fixture directory is the entire PATH of the test subprocess. The
temporary Rust store only supplies a watch. No product state is imported.
Run `bin/guard kern/provider/check --rust` to regenerate the reference in
a temporary directory, compare it with the committed files, then run Kern.
For a separate copy to inspect, use the commands below.

```sh
work=$(mktemp -d /var/tmp/provider.XXXXXXXX)
export TMPDIR="$work" P3_PROVIDER_REFERENCE="$work/reference"
export CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2
bin/guard cargo test --locked --offline -p omarchycode --lib -- --ignored --exact provider::kern_reference::freeze
diff -ru kern/provider/reference "$work/reference"
```

The launch suite in `src/provider/kern_reference/launch.rs` uses the
locked Rust code at `1eb10d6`. It stages synthetic files through
`TurnFiles::save`, selects options through `Store::turn_profile` and
executes the resulting request. The child reports argv, cwd, selected
environment entries, the Claude input bytes and the decoded Codex
requests. Object keys are sorted, duplicate keys rejected and list order
preserved. Only the random fixture and staging directories become
`$BASE` and `$FILES`. The 28 resulting traces live under `reference/launch`.

The original stream reference revision is `bf27a81`. Kern
`8d2f2f0` added child processes, `0219c46` added JSON record I/O and
`a5e100b` and `e02f0a5` corrected number, array and null handling.
Kern `364b3e3` added the source includes used by this task.
Kern `ae36079` added checked writes so a broken pipe can be handled before
the runner exits.

## Boundary

The runner takes `claude` or `codex`, an absolute executable path, a deadline in
milliseconds (1 to 3,600,000), a UTF-8 prompt argument (up to 131,071
bytes on Linux) and an absolute working directory. Standard input is a
control pipe. Any byte cancels the group. EOF leaves the turn running. The consumer must drain stdout.
The trace writes text as byte length, colon and UTF-8, preserving newlines.
It ends with idle (exit 0), failed (1), timeout (124) or stopped (130).
Bad arguments exit 64 and a launch failure exits 127.

| Rust behavior | Cases |
| --- | --- |
| Claude preview and authoritative result, split UTF-8, CRLF, ignored thinking, EOF without newline | split |
| No confirmation after a nonzero exit, missing result or blank reply | exit, empty, missing, blank |
| Broken JSON, provider failure and data after a result | malformed, truncated, failed, extra |
| Cancel after a live preview, deadline after both pipes close | cancel, timeout |
| Simultaneous 96,000-byte prompt tail and 176,000 bytes on stderr | pressure |
| Child closes stdin before the 96,000-byte tail finishes and still returns a valid result | earlyclose |
| Claude tool lifecycle, duplicate result, input and cache tokens, per-model costs and first context | tools, models, context |
| Claude missing tool ID, rejected execution, NUL and oversized reply | incomplete, denied, null, big |
| Claude refusal on stderr after a valid result, control and direction characters in tool labels, Unicode whitespace | refusal, labels, whitespace |
| Claude preview and diagnostic overflow | largepreview, diagnostics |
| Codex handshake, prompt escaping, foreign notifications, latest answer and confirmed turn despite exit 9 | live, exit |
| Codex tool states, file names, two rejected approval requests with numeric and string IDs, usage updates | tools, approval, usage |
| Codex interrupted preview, missing or mismatched fields, unsuccessful and incomplete turns | cancel, noanswer, mismatch, failed, missing, closed, startup, unexpected |
| Codex shutdown grace, final line at EOF, malformed response ID and measured zero tokens | shutdown, partial, malformedid, emptyusage |

The timeout trace normalizes Rust's unwatched 20-second timeout to the
same event as Kern's 500 ms test deadline. The other cases use watched
Rust turns and a 5-second Kern deadline. The runner caps the stream at
32 MiB, diagnostics at 8 MiB, Claude previews and individual replies at
2 MiB each and accepts fewer than 262,144 lines. The cancellation test
waits for a live preview before sending a byte. The Claude fixture forks
a second process holding a lock so the check can detect a surviving child.
A completed Codex turn gets up to two seconds to shut down. An additional
Kern test closes the Codex input pipe before a required RPC response and
checks the error and release of a child-held lock.

## Scope

`wire.kn` defines the JSON layouts. `claude.kn` follows
`src/provider/native.rs` and `src/statistics/parse.rs`. `codex.kn` follows
`src/provider/codex.rs` and its activity module. The outbound handshake
uses built-in defaults for one text input and one root. Unsolicited
requests receive the same refusal as Rust. The fixture reads and checks
each response before continuing. `activity.kn` pairs tool events by ID as
in `src/work.rs`. Timing is excluded from the traces. Usage rows carry
model, uncached input, cached input, cache writes, output, reasoning and
cost in microdollars. A question mark denotes an absent measurement.

This standalone task limits thread and turn IDs and model names to 4 KiB,
the tool registry to 4,096 calls and 8 MiB of labels and IDs, and the
outgoing queue to 2 MiB. It accepts up to eight listed models and costs
in fixed-point notation with at most six decimal places. Its decoded
arena is 32 MiB including nested values. The Rust product still handles
profiles, persistence, files, notices, steering, hooks, other providers
and interactive permission tickets. Open differences include malformed
Codex diagnostics, lossy UTF-8 handling in stderr refusals, long model
names and record limits.
