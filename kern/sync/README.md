# Offline project draft exchange

The native task exchanges only text explicitly saved with [project drafts](../store/README.md#explicit-project-drafts). Each invocation opens one trusted native workspace. It has no network, discovery, installation, home lookup, provider or editor integration. It reads the workspace log and projects, project_drafts and draft_families tables. It never opens the local undo table, private recovery or queue files. It never sends paths, local project numbers, messages, attachments or undo text. A removed save travels as a tombstone.

Build from the repository root with a private temporary directory.

```sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
source kern/env.sh
work=$(mktemp -d /var/tmp/draft-peer.XXXXXXXX)
bin/guard python3 -B kern/sync/build.py "$work/sync"
```

[build.py](build.py) composes the real [store](../store/store.kn) with the [core](../core/core.kn) immutable merge procedures. Core sees numeric local owners, exact byte slices and negative lengths for absence. At most 32 changes and 32 prior versions enter its tentative log. The binary has only the commands below and needs no Python or Rust at runtime.

## Choosing projects

Rust identifies a project by the lowercase BLAKE3 hex digest of its exact UTF-8 name. Case, normalization and whitespace matter. A repeated local name excludes every instance. Matching works across different project numbers and unrelated folders. Two unrelated projects with the same name also match. Review the exact intended subset on both sides before exchanging text. Hashes of guessable names are not secret.

| Command | Input | Output |
| --- | --- | --- |
| `sync DIR projects` | None | Sorted manifest of all locally unique projects |
| `sync DIR shared` | Peer manifest | Sorted intersection with local projects |
| `sync DIR export AFTER` | Approved manifest | One outgoing page after the local sequence AFTER |
| `sync DIR import AFTER` | Locally approved manifest followed by an incoming page | Last accepted peer sequence in decimal and LF, or AFTER for an empty page |
| `sync DIR reconcile SENT RECEIVED` | Locally approved manifest followed by an incoming page | Eight-byte accepted peer sequence followed by the outgoing page as of entry |

The manifest prefix on a write comes from local policy. Never let a sender supply that prefix. Import checks the embedded manifest against it byte for byte and verifies every key against current, unambiguous local names under the same lock. A renamed or duplicated project requires a new intersection. Cursors are nonnegative signed 64-bit sequence numbers. Start both at zero for each new workspace pair and approved set. The caller holds the cursors. A cursor from another pair, an older restored workspace or a different set can skip saves.

## One round

1. A exports after its last acknowledged local sequence. B receives that page with B's own approved manifest.
2. B reconciles with SENT equal to B's last acknowledged local sequence and RECEIVED equal to A's export cursor. It prepares its own outgoing page before applying A's page. It emits nothing until validation and commit succeed.
3. A checks B's acknowledgement against the last uploaded sequence, then imports B's page with A's own manifest and B's export cursor. Advance the two cursors only after both calls succeed. Repeat until both pages are empty. [peers.py](peers.py) bounds the driver at 128 rounds, like the Rust peer.

An incoming page must start at the expected cursor and its sequences must strictly increase. Gaps are normal. Import assigns fresh local sequences, including for deletions and newly learned family links. Exact duplicates consume the peer sequence without appending another record. Deletion wins even over a delayed live copy. An older peer can omit a family without stripping a known link. A different owner, conflicting body or incompatible family rejects the entire page. Siblings from concurrent edits survive together. The normal store marks them parallel.

## Local binary protocol

Use stdin and stdout. Close input at the end of a request. All integers are little-endian. The maximum request size is 700000 bytes. Lengths count bytes. There is no padding or trailing newline on binary outputs.

* A manifest is ASCII `DSP1`, a u32 count and that many 64-byte lowercase ASCII hex digests in strictly increasing order. Up to 2048 keys are allowed. The native one-chunk hash accepts unique names of 1 to 1024 bytes. Native project creation caps names at 128 bytes.
* A page is ASCII `DSC1`, an i64 starting cursor, a manifest, a u32 row count and 0 to 32 rows. The maximum valid page is 529048 bytes.
* Each row contains an i64 sequence, the 64-byte project digest and three length-prefixed fields in order. These are draft ID, body and family ID. Each field begins with a u32 size. Size 0xffffffff denotes absence and consumes no payload. IDs are exactly 32 ASCII hex bytes, case preserved. The draft ID is required. A family requires a live body and must differ from the draft ID.
* A live body is nonblank UTF-8 without NUL, at most 131072 bytes. The page budget is 393216 body bytes. Export stops before the first row that would exceed either limit. Absent bodies are removals. No trimming, newline conversion, normalization or escaping occurs.

## Durability and boundaries

The task buffers input before locking. Reads hold a shared lock. Import and reconciliation hold one exclusive lock through replay, preflight, the single KTL1 append if needed, sync and reply. No extra checkpoint tables are required. Use the ordinary store compactor. On validation failure the task exits 2 with a diagnostic and no response. A lost response or write error can leave a complete commit. Retry at the original cursors. Exchange ignores incomplete final records and refuses suspect complete tails on reads and writes.

This protocol assumes trusted local bytes and a stable workspace. It does not authenticate peers, protect packet integrity or provide encryption. It is separate from Rust's HTTP protocol. Peer identity binding, permission UI, durable per-peer checkpoints, transport, discovery and background scheduling remain outside this milestone. A full rescan from zero is safe for unchanged mappings. Keep exchange data private and discard it after use.

## Offline checks

Run `bin/guard kern/sync/check` with the exports above. Use `P3_VERIFY_GUARDED=1 bin/guard kern/sync/check` to rebuild the focused [Rust reference](reference.rs) in disposable state and compare the project hashes and both core captures byte for byte.

The CLI comparison replays 216 Rust import cases with committed rows and errors, and 30 Rust export selections. The latter give valid full family IDs to the page model's short labels and omit links on tombstones. The core framing adapter's 170 invalid text cases have no direct binary counterpart. The peer tests exercise malformed binary requests separately, including invalid UTF-8. They cover differently numbered projects, stale scope and cursors, independent edits, byte preservation, deletion, competing writes, replay, interrupted appends, lost replies, corruption, restart and store compaction. No real accounts, private user data or network are involved.
