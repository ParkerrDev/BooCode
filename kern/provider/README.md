# Provider runs in Kern

Run `bin/guard kern/provider/check` from the repository root on x86-64 Linux.
The check builds `provider.kn` with `--io --spawn` and compares stdout,
stderr and status against 12 frozen cases. Only the synthetic child runs.
It needs Python 3 at `/usr/bin/python3`. The child has an empty environment
and runs in a fresh directory under `/var/tmp`. No accounts are needed.

## Reference

The ignored Rust test in `src/provider/kern_reference.rs` calls
`provider::execute` and applies `work::Log::record` as in `src/run.rs`.
The fixture directory is the entire PATH of the test subprocess. The
temporary Rust store only supplies a watch. No product state is imported.
Regenerate into a new directory and compare before replacing any files.

```sh
work=$(mktemp -d /var/tmp/provider.XXXXXXXX)
export TMPDIR="$work" P3_PROVIDER_REFERENCE="$work/reference"
export CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2
bin/guard cargo test --locked --offline -p omarchycode --lib -- --ignored --exact provider::kern_reference::freeze
diff -ru kern/provider/reference "$work/reference"
```

Rust reference revision `bf27a81` with its locked dependencies. Kern
`8d2f2f0` added child processes, `0219c46` added JSON record I/O and
`a5e100b` and `e02f0a5` corrected number, array and null handling.

## Boundary

The runner takes a protocol, an absolute executable path, a deadline in
milliseconds (1 to 3,600,000) and a UTF-8 prompt argument (up to 131,071
bytes on Linux). Standard input is a control pipe. Any byte cancels the
group. EOF leaves the turn running. The consumer must drain stdout.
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

The timeout trace normalizes Rust's unwatched 20-second timeout to the
same event as Kern's 500 ms test deadline. The other cases use watched
Rust turns and a 5-second Kern deadline. The runner caps the stream at
32 MiB, diagnostics at 8 MiB, previews and replies at 2 MiB each and
accepts fewer than 262,144 lines.

This is a standalone runner. The Rust product still handles profiles,
watch state, persistence, attachments and project policy. The first
slice covers Claude text. Tool activity, usage, Codex, stderr refusal
detection and recovery from a child closing stdin early are open.
