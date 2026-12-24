# Durable conversation branches

Build the native store with [branch commands](commands.kn) from the
repository root. The output is a single Kern executable. It uses the
same store directory, lock and log as the ordinary store build.

```sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2
source kern/env.sh
work=$(mktemp -d /var/tmp/p3-branch.XXXXXXXX)
bin/guard python3 -B kern/branch/build.py "$work/store"
```

[build.py](build.py) stages Kern's native forms and whitespace helpers
with the private [branch planner](../core/branch.kn). The compiler
resolves includes under one directory. The helper adds declarations,
procedures and command dispatch to a temporary copy of
[store.kn](../store/store.kn). It checks each insertion site occurs once.
The direct store build stays available for existing consumers and does
not include the extra commands. Python only runs during build and tests.

## Commands

Run `store DIR COMMAND` on a store containing the imported tables.
Arguments are decimal integers. A version of zero requires an unedited
message. Omitting the version skips that check. Standard input is raw
UTF-8 through EOF, including any trailing newline. Use `printf %s`
when sending a turn. Commands without input do not wait for EOF.

| Command and arguments | Standard input | Operation |
| --- | --- | --- |
| `branch MESSAGE [VERSION]` | None | Copy through the selected message, even during a run |
| `branch-edit MESSAGE [VERSION]` | Replacement | Fork and revise the copy |
| `retry MESSAGE [VERSION]` | None | Return the prompt and files, copying only earlier messages |
| `retry-edit MESSAGE [VERSION]` | Replacement | Retry with the submitted text under Rust's edit rules |
| `snapshot THREAD [SECOND]` | None | Copy one saved transcript or concatenate two compatible sources |
| `rewind THREAD` | Turn | Fork before the latest local request, allowing a matching live turn to stop |
| `rewind-checked THREAD PROMPT REVISION MAY_STOP` | Turn | Check the preview, permitting cancellation only if `MAY_STOP` is 1 |

The result is a Kern table with columns `thread prompt token name mime size`.
The first row contains the new ID and optional prompt. Further rows
repeat the ID and describe each retry file in attachment ID order.
Missing values are `~`. No provider starts. Reopen with `threads`,
`messages ID` or `table NAME 1` for the full stored rows.

## Search sent prompts

`store DIR catalog BEFORE` accepts a UTF-8 query on stdin, up to 512
bytes. Use 0 for the newest page. For the next page pass the sequence
of the last displayed row. A page has at most 16 prompts or 128 KiB of
raw bodies. The `sent` table carries the query, pagination flag and
whether another matching row exists. The row table has only `seq body`.
Its rows come exclusively from `prompts`. The literal search folds ASCII
case and keeps the original body, including whitespace and line breaks.

## Desktop pane transactions

The [desktop](../desktop/README.md#local-workspace) builds this same
executable. Its private command is
`store DIR pane-change KIND SLOT VALUE VERSION ACTIVE ID...`.
The last one to four IDs are the full order the window displayed.
SLOT and ACTIVE are one-based positions. The store checks the order
under the exclusive lock before planning any write.

| Kind | Operation | Value and version |
| --- | --- | --- |
| 1 | Split | 0 and 0 |
| 2 | Create child and freeze handoff | 0 and 0 |
| 3 | Close a pane | 0 and 0 |
| 4 | Replace a pane with a new thread | 0 and 0 |
| 5 | Fork a message belonging to SLOT | Message ID and exact version |
| 6 | Open a different thread in SLOT | Thread ID and 0 |
| 7 | Edit a message in SLOT | Message ID and exact version |
| 8 | Undo a saved edit | Message ID and exact version |
| 9 | Redo a saved edit | Message ID and exact version |
| 10 | Fork with replacement text | Message ID and exact version |

Kinds 7 and 10 require a little-endian four-byte length and that many
UTF-8 bytes before the preview. No other kind takes a body. Keep stdin
open for the separate acknowledgement. The store reads the body before
acquiring its write lock. It checks the owner and message version under
that lock. In-place edits share the direct store's revision planner.

Read one version with `store DIR revision THREAD MESSAGE VERSION DEPTH`.
Depth zero returns the current text. Depth one returns the most recently
replaced text. The result includes the role, depth, earlier version count,
redo availability and full body. Reading an older version leaves both
stacks alone. Desktop reads reject bodies over 256 KiB.

The detached desktop editor uses
`store DIR revision-page DEPTH SLOT MESSAGE VERSION ACTIVE THREAD...`.
Both pane numbers start at one. Supply the complete displayed order of
one through four threads. The reader checks it under the same shared
lock as the owner and version. A changed sibling pane invalidates the
selection even if the message is still visible. The response appends a
`revision_target` table with one `binding` string containing the arguments
from slot through the final thread, in decimal separated by single spaces.
The original `revision` query keeps its single-table response.

[panes.kn](panes.kn) stages the new order and related records in one
KTL1 frame. It replays that frame in memory and emits the new
`desktop-view` as a little-endian 32-bit byte length followed by Kern forms.
The host starts the replacement renderer and restores editors by thread
ID. After reading the first complete frame, the host writes byte 1 to
standard input and checks the exit status before switching windows.
EOF or a different byte cancels the operation. The host limits the
exchange to 15 seconds. An interruption after acknowledgement requires
reloading the store to determine whether the frame committed.

[panes_test.py](../desktop/panes_test.py) exercises this exchange
through the two compiled tasks. Run `bin/guard kern/desktop/check`.

The CLI reads request text before locking and rejects input over 2 MiB
after the first excess byte. The planner applies role-specific limits.
Under `begin_write()` it checks the committed log, replays current rows,
checks versions and scopes, and allocates IDs. A complete damaged final
frame or invalid full header stops the write. A short final append can
be trimmed by the store after validation. One `tx_commit()` publishes
the entire copy, including both stop flags for a live rewind. Output
starts after the store syncs and closes the log. The lock lasts until
process exit. If the response is lost after publication, reopen and
inspect the store before retrying. Repeating a fork can create another
thread.

## Compaction and limits

The store can compact all 18 tables changed by these operations. The
original eight are `threads`, `messages`, `prompts`, `revisions`,
`message_versions`, `context_versions`, `conversation_branches` and
`thread_speed`. The other ten appear below. Each uses its first integer
column as the key. A question mark marks a nullable value.

| Table | Columns after the key |
| --- | --- |
| `thread_models` | `model text` |
| `thread_effort` | `level text` |
| `thread_folders` | `path text` |
| `thread_merges` | `source integer?`, `through integer?` |
| `provider_transfers` | `sender text`, `recipient text` |
| `transfer_details` | `sender_model text?`, `shared_messages integer?`, `shared_bytes integer?`, `shared_files integer?` |
| `prompt_models` | `provider text`, `model text?`, `effort text?` |
| `message_citations` | `quotes text` |
| `attachments` | `message integer`, `source text`, `name text`, `mime text`, `bytes integer`, `content bytes?` |
| `live_turns` | `turn text`, `openair_stop integer`, `stopping integer` |

Attachment content has a distinct binary type. The store checks the
original column and each logged change, even a put that a later operation
overwrites. A missing attachment body is allowed. Text in a binary column
is refused before any replacement.

When even one unsupported table occurs in the log, `compact` exits 2
with `store: unsupported table in change log` before replacing files.
Keep the entire log. Reads and further appends still replay it.
Long histories can reach native capacity limits. The planner shares
a 160 MiB arena with the store.
KTL1 limits each transaction to 16 MiB and 65,536 changes. The reader
retains at most 262,144 changes and 2,097,152 logged cells.

## Verification

```sh
bin/guard cargo run --locked --offline --example kern_core_reference -- "$work/fresh"
bin/guard diff -qr kern/core/reference "$work/fresh"
bin/guard kern/core/check
bin/guard kern/branch/check
bin/guard kern/store/check
bin/guard python3 -B tests/boundaries.py
```

The [Rust reference](../../examples/kern_core_reference/branches.rs)
records return values, complete row changes and fresh reads from
`Store::snapshot` and `Store::messages`. [persistent.py](persistent.py)
runs 69 operations in independent CLI processes. For 32 commits it
compares the result, one complete new record, every affected table and
both reopened views. For 37 rejections it requires the Rust error, empty
stdout and unchanged table and log bytes.

Four early compactions and a fifth after the full history must reproduce
the Rust checkpoints. Each changed schema is also compacted separately.
The check interrupts all 18 table replacements and the final log replacement
after each write, file sync, rename and directory sync. At all 76 stops,
readers must recover messages, attachment bytes and live turn state.
Retrying must reproduce every expected table byte and retire the log.
Malformed tables, hidden invalid changes and unknown schemas must leave
the files unchanged.

Two writers compete on each of a snapshot, a two-source merge and a checked live
rewind. They must wait for exclusive and shared locks and observe history
installed while waiting. Only one live stop can succeed.

A child-only file size limit cuts a merge and a live rewind after 35 bytes
of their records. Reopened readers must see the previous Rust state,
a stale write must leave the torn tail intact, and a valid retry must
restore one complete record. Other checks cover invalid input, lock
failure, damaged tables and records, and an oversized copy across two
valid log records. These Linux tests cover local process and file errors.
Power loss and physical storage faults remain untested.

The x86-64 Linux run used P3 base `869fa1d`, frozen reads from `15668f8`
and the shared Kern tree at `dbe00da`. Compiler SHA-256 was
`23ea4879be8d7b293086bb577aabafdfb4fc89a4bdaa8bab91426be0611e2525`.
Fresh reference output matched byte for byte. All three checks above
passed, including the existing 25 store queries on both builds.

A separate compatibility run staged the committed store sources and
fixtures from `7c7d0a3` in a temporary directory. The branch suite and
that revision's layout and thread creation suites passed on the same
binary. That revision added compaction for `thread_folders`. The combined
store now supports the other nine schemas as well.
