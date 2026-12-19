# Store

The thread store and history in Slop. The Rust store (`src/store.rs`,
`src/schema.sql`, `src/history*`, `src/recovery*`) stays the reference.

## Design

The [one-time importer](../../examples/store_import.rs) copies each
SQLite table to a [KTB1 file](https://github.com/ParkerrDev/slop-lang/blob/master/forms/storage.md).
Native Slop tasks read and write those files. Keep the original
database for recovery.

| Part | Where | What it does |
| --- | --- | --- |
| [store.kn](store.kn) | Slop task, built with `--io --files --include "$KERN_TREE"` | Reads the KTB1 tables of a store directory, replays its KTL1 change log (`log.ktl`) over them and answers the store's queries as Slop table bodies. `append` adds one transaction to the log |
| [examples/store_import.rs](../../examples/store_import.rs) | Rust, one-time | Copies every table of a SQLite store into one KTB1 file each, with a leading `rowid` column where the table has no integer key |
| [examples/store_reference.rs](../../examples/store_reference.rs) | Rust, reference | Builds a synthetic SQLite store and freezes the Rust store's answers |
| [refresh](refresh) | script | Rebuilds the synthetic store, the answers and the imported Slop tables |
| [check](check) | script | Builds store.kn, compares every case with the Rust answers on a copy of the reference store, then runs replay.py, writes.py, revisions.py, compact.py, recovery.py, layouts.py, creation.py, drafts.py, turns.py, receipts.py, activity_test.py, harness.py, incidents.py and the [profile checks](../accounts/README.md) |
| [replay.py](replay.py) | Python, test | Compares the native change-log replay and writer with Slop's reference `forms/log.py` |

Slop returns a table with a header and one row per line. Strings use
JSON escaping, null is `~` and booleans are 0 or 1.

### Opening an existing workspace

The [store](store.kn) checks the log and all known table headers before
creating a missing lock and again after acquiring the lock. A concurrent
upgrade blocks the next read or write. A newer numbered format returns
status 2, one update message and no output on stdout. Keep the workspace
intact and open it with a compatible version. Replacing the version bytes
by hand can make incompatible records appear readable.

The same checks protect the store inside the picker, branch, statistics,
rewind and delivery helpers. The [project build](../projects/build.py)
and [store tests](format_test.py) check the ordered names and encoded
types against 87 imported and five optional schemas. These include
`retry_receipts` for file retries. Sparse commands can read a subset. Opening a project, starting a watcher on a new thread and opening
the terminal require a thread table. [Draft sync](../sync/README.md#workspace-compatibility)
has its own exit status and rules for partial exports.

KTB1 places each name and type tag before its values. The reader walks
lengths, presence bits and tags in 4 KiB pages, skips long literals by
file offset and stops after the final tag. It checks all 424 columns
without decoding text, constructing rows or using the store arena.
For example, changing `reply_usage.cost_micros` from integers to text
blocks even an unrelated pane save until a compatible copy is restored.

Each signature in `format_registry` starts with one letter per column. I accepts
plain, fixed-width, delta and run-encoded integers. T accepts text, B
binary data and R real numbers. The nullable flag does not change the
type. The [test fixtures](schema_cases.py) derive the expected types from
[the application schema](../../src/schema.sql) in memory, plus the row IDs
added by the importer and the five native tables. The shipped reader
uses only Slop.

Opening also checks the directory for new tables. The table namespace
is a lowercase ASCII letter followed by zero to 63 lowercase letters,
digits or underscores, then `.ktb`. A new name in that namespace stops
the application even when no change to the table has been logged. The
scan accepts up to 4,096 directory reads of 8 KiB including the final
read. Staging files and sync checkpoints have separate naming rules.

Every committed KTL1 put and delete must refer to a known table, including
changes later overwritten or deleted. The reader checks key length, put
width and the kind of every non-null cell, including each delete key.
A complete frame with valid checksums but an unreadable payload stops
the operation even at the end of the log. A partial append still follows
Slop's torn-write recovery rules. Under the workspace lock the store
keeps the validated changes for replay. It decodes each valid frame once.

The low-level `table NAME KEYS [EXTRA ...]` and `append [EXTRA ...]`
commands let a caller declare additional existing tables for a single
operation. For example, `store DIR table notes 1 notes links` inspects
a separate store with two extra tables named `notes` and `links`.
List all extras each time. A missing, repeated or built-in name is
refused. The caller supplies the schema for such data and assumes
responsibility for the raw payload. A declaration never changes the
application's accepted schemas. Keep experiments in disposable copies.

An empty or entirely null column has no encoded type. A change of
meaning within a type, or a change to a constraint alone, can remain
invisible. Readers still verify checksums and rows on demand. Writers
must share the lock and keep the workspace directory stable.

#### Checking stored values before use

Under the workspace lock, the application checks required fields and
[stored value rules](#compaction-and-restart) in each affected table
it loads. This covers `threads`, `messages`, `message_versions`,
`context_versions`, `live_turns`, `conversation_branches`, `panes`,
`prompt_models`, `transfer_details`, `harness_modes`, `reply_context`
and `reply_usage`. Checks run before log replay. Neither a later
replacement nor a deletion can hide a bad committed Put. The reader
ignores incomplete log tails as before. Role checks reuse dictionary
entries only within the current table. Scalar length checks use the
validated UTF-8 in the current image and its committed changes.

The check is local to the tables an operation needs. It does not audit
unopened tables, prove every cross-table reference or verify logical
uniqueness. The header check alone cannot certify the values. Use the
raw `table` and `dump` readers on a copy to inspect damaged data. Keep
the original log with the tables. The generic `append` writer remains
a low-level tool and can create records the application refuses.

#### Checking workspace relationships

Run `store DIR check-links` on a complete import or an initialized
workspace. Under one shared lock it checks the final replayed rows
across all 87 imported tables and any of the five optional native
tables below. Success prints `ok`. An invalid link,
missing base, required null or duplicate logical key stops the read
with exit 2. Opening the workspace can create its lock. The command
never rewrites a table or the log.

The [schema comparison](relations.py) derives the 85 foreign keys
and 53 secondary unique keys from the pinned SQLite schema. These
include compound references, nullable keys, the open incident index
and ASCII case folding on GitHub view names. Only the tests and
generation step need Python and SQLite. Slop checks primary key order
and releases each leaf table after checking it. Parent tables and the
largest leaf must fit the existing arena and cell limits together. Each
secondary index accepts at most 2,097,152 non-null keys. The audit does
not reproduce every SQLite `CHECK` or trigger.

For tables with at least 16 rows, a strictly increasing integer key
can prove uniqueness in one pass. This also works when a second
column holds a name. Otherwise, short text keys can share the
decoder's hash buffers. For an integer and text pair the reader checks
both the entire owner ID and exact text bytes on each match. It skips
null components. A key longer than 64 bytes or a bucket needing more
than 16 entries restarts the check with the full sort. Partial indexes
and case-insensitive pairs keep their specialized comparisons. No
index survives a table load.
For integer references the last matching row and the next two rows
are checked before binary search.

| Native table | Relationship checked after replay |
| --- | --- |
| `provider_profiles` | Ordered profile IDs, distinct names and declared argument counts |
| `provider_args` | Every required position belongs to its profile, with no surplus slots |
| `provider_choices` | Every positive version belongs to a saved thread |
| `retry_receipts` | The destination exists. A nonzero tip is a message in that thread |
| `send_tickets` | Tickets have sequential IDs and unique keys. Acceptance links a user prompt and its turn to the same thread |

The audit accepts an empty arguments table installed before the first
profile. A retry still points at the copied prefix after later replies.
A sealed absence can refer to a thread that is gone. Its prompt ID must
be zero and its body and turn empty. An accepted prompt can be edited,
so the current message can differ from the original send text. Keep the
ticket ledger and its count together. The delivery protocol still checks
the count, digests and exact request before resolving a ticket.

Before allocating identities, conversation writers check the incoming
references to projects, threads and messages, plus secondary keys in
the tables they load, including the prompt catalog. Project creation
checks incoming project and thread references. Both paths include
provider choices, retry receipts and send tickets. These checks run inside
the write lock before publication. They prevent a newly allocated ID
from taking ownership of unrelated history. Sparse fixtures may omit
an unused table. A committed change to a missing table in scope or
a live link to an absent parent still fails. A transaction can place
a child before its parent, and a later committed repair can resolve
a dangling link. The per-record checks above still apply before replay.
Ordinary searches and workspace reads keep their existing scope.

`bin/guard kern/store/check --opt` compares the embedded plan with
the schema and runs the [relationship cases](relations_test.py).
After a deliberate schema change, inspect the output of
`PYTHONPATH="$SLOP_TREE" python3 -B kern/store/relations.py --print`
and update `link_plan` in `store.kn` together with the fixtures.
`bin/guard kern/sync/check --cross` reuses the read-only export probes
to run the same snapshot checks on x86-64 and emulated ARM64. The
probes replace locking with a format scan on quiescent copies and use
bounded reads in place of seek. Only the normal store exercises writers
and competing processes.

#### Delivery history costs

The [ledger measurement](measure_ledger.py) compares two versions of the
store on disposable workspaces. From the repository root, use Slop with
both its native storage library and its Python table tools available.

```sh
source kern/env.sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2
scratch=$(mktemp -d "$TMPDIR/ledger.XXXXXXXX")
git show 312d801:kern/store/store.kn > "$scratch/earlier.kn"
bin/guard python3 -B kern/store/measure_ledger.py "$scratch" "$scratch/earlier.kn" kern/store/store.kn > "$scratch/times.kn"
bin/guard python3 -B kern/store/measure_ledger.py "$scratch" "$scratch/earlier.kn" kern/store/store.kn --probe > "$scratch/probe.kn"
```

Each table has 32 measured pairs after four warmups. Side 0 is the earlier
store, side 1 the current store. Each runs in a new process on the same
input. The runner compares the committed log bytes, reopens each edited
history and restores the starting log outside the timer. The second run
also measures publication and time inside file and directory sync calls
in temporary builds. These intervals include time off CPU.

The rows model relational checks at three sizes. Their proof strings
are placeholders. For real ticket binding, `bin/guard kern/send/check --rust`
uses an offline child, compares the exact prompt including a rolling
32 messages, then checks recovery, duplicate rejection and ownership
after compaction.

#### Sharing the checked history within one write

The store borrows the locked thread and message images while preparing
a change. It retains neither across processes. Creating a root thread
or rearranging panes can release the transcript immediately after
the relationship checks. Finishing a turn uses the images that passed
the ownership checks. No cache file or new workspace format is needed.

While checking the locked log, the store marks the exact tables with
committed changes. Tables outside this set still undergo value, required
field and key order checks. They can skip scanning the same operations
again. Adding a preview frame invalidates the set. The renderer replays
the complete log, including the proposed puts and deletes, over the
retained images before asking for acknowledgement. Cancelling the
preview discards those in-memory changes.

The [decode counter](reuse_test.py) runs with `kern/store/check`.
`P3_VERIFY_GUARDED=1 bin/guard kern/branch/check` imports an 84 MiB
SQLite conversation using Rust and saves a reply in another thread.
It also checks cancelled and accepted edits, duplicate callbacks,
reopening and the original message file digest. The large test uses
disposable files. Set `TMPDIR` to a directory with room for both
the database and the imported workspace.

A turn also borrows the checked reply table. A bound launch keeps
the ticket table after releasing the planner's temporary tables. The
thread, messages and replies it references must still be held. New
snapshots cannot reuse these two handles.

The store can replay nine history tables in the space occupied by
their loaded columns. These are messages, reply turns, send tickets,
first-request context, usage, turn issues, activity, tool details
and attachments. A log made entirely of puts above the last stored
ID can extend the loaded columns in memory.
The reader verifies the primary keys, sorts the changes, uses the last
put per ID and moves columns from right to left before filling the new
rows. Edits, deletes and inserts between existing IDs use the same
loaded space. The reader identifies runs of surviving rows, moves
each run in the direction that preserves unread cells and writes the
replacement rows last. It recalculates column types when the last
non-null value disappears. Neither operation rewrites the files.

The loaded table must be nonempty, keyed by one integer and occupy
the end of the cell array. Other cases still use general replay,
which can need a second copy. Both the base and the result must fit
the native cell and byte limits with the other live tables. The
[replay tests](reuse_test.py) compare both paths with the Python
reference, including growth, shrinkage, torn frames and repeated
changes to the same key.

`bin/guard kern/send/check --rust` uses the [watcher regression](../send/history_test.py)
with 160,000 synthetic tickets imported from SQLite. It edits the
oldest synthetic prompt, undoes and redoes the edit, and checks
context, reply storage, restart, explicit recovery and duplicate
refusal. A larger imported transcript must fail before acceptance
and leave the log unchanged. No account or provider is required.

A second history of that size includes an attachment, a first-request
count, a usage record and two tool calls per turn. After two new sends,
the test compares the stored reports, checks each proof and duplicate
refusal, opens the tool details from both the CLI and the terminal,
and checks the 90-day Usage report. It compares the attachment file
digest and log before and after inspecting the saved replies.

The relationship check keeps activity and tool details together for
their foreign key, then releases both before the ticket check. A
receipt writer retains IDs and source strings while it checks
each table in turn under the same lock. A tool lookup releases the
messages after checking the selected version. The terminal keeps its
messages, reuses its conversation index for issue counts and releases
the attachment and issue tables during inspection. Leaving Saved
tools reads a fresh conversation snapshot, so changes made in another
window can appear when returning to the conversation.

#### Reading large attachment histories

The relationship audit, terminal, branch planner, retry and inspection
commands can read an attachment table larger than the store's 160 MiB arena.
For images from 1 MiB through 4,294,967,295 bytes with a binary content
column, the reader retains the six metadata columns and any presence
bitmap. It reads the binary dictionary in 64 KiB pages. The ordinary
decoder still handles smaller images that fit and all-null columns.

Before using a row, the reader checks the entire image, including
the checksum, dictionary references and duplicate literals. An equal
length and fingerprint trigger an exact comparison of the two spans.
A negative content offset is a private in-memory reference to the
original file. It never appears in a stored record. A reference in
the dictionary shares its literal's file position. Replayed content
in the log remains in memory.

The audit closes its file after verification. A client that can select
a file retains the open descriptor so a replacement at the same path
cannot silently change its selection. Copying, retry and Rewind
read the selected bytes from that descriptor, check the fingerprint
and use the original content for transaction rows and review digests.
Writers must honor the workspace lock and replace complete images.
The short fingerprint checks consistency. It cannot authenticate data.

Metadata, the log and pending transactions still need to fit in memory.
The 16 MiB selection and transaction limits still apply. A successful
send does not imply that a large file history can be copied into one
transaction.

The [large file tests](../send/attachment_test.py) run in
`bin/guard kern/send/check --rust`. The
[measurement driver](../send/measure_attachments.py) compares checks
and single-frame terminal sessions on the same synthetic workspaces.
Run it on Linux from the project root with a published Slop checkout.

```sh
source kern/env.sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
work=$(mktemp -d "$TMPDIR/attachment.XXXXXXXX")
mkdir "$work/earlier"
git archive 195ffb1 | tar -xf - -C "$work/earlier"
bin/guard cargo build --locked --offline --example store_import
bin/guard python3 -B "$work/earlier/kern/terminal/build.py" "$work/base/terminal"
bin/guard python3 -B kern/terminal/build.py "$work/current/terminal"
export STORE_TMP="$work/current"
driver=(python3 -B kern/send/measure_attachments.py "$STORE_TMP" "$SLOP_TREE"
  "${CARGO_TARGET_DIR:-target}/debug/examples/store_import" "$work/base")
for run in 1 2; do
  bin/guard "${driver[@]}" > "$work/attachment-$run.kn"
done
bin/guard "${driver[@]}" --resident > "$work/resident.kn"
```

#### Inspecting large attachments

Use `store DIR table attachments 1` for the locked workspace with the
committed changes applied. Use `store DIR dump PATH` for a standalone
KTB1 file at any path. The second command ignores the log and takes no
workspace lock. Inspect a stable file or a copy.

Both commands validate the complete image before writing the header.
Binary content prints as `0x` followed by two lowercase digits per byte.
Empty content prints as `0x` and a missing value as `~`. Repeated files
print in full on each row. Keep the output private and allow for its
expanded size. Check for a successful exit before consuming a saved
dump. An I/O error or an in-place change detected during the second
read can leave partial output.

The reader recognizes the seven attachment columns in order. Its
second pass reads up to 8 KiB at a time from the pinned file and
rechecks each literal's fingerprint. Raw inspection streams files
independently of the selection limit. Other schemas and composite
keys still require a full image in the arena.

The [inspection tests](inspect_test.py) run at the exact 160 MiB
arena size during `kern/store/check`. To check the largest supported
image and compare thousands of small files with an earlier build,
run these commands on Linux from the private repository root.
Set `TMPDIR` to a private, disk-backed directory. The limit test
creates a sparse file and checks all the output through a pipe.

```sh
source kern/env.sh
export STORE_TMP="$(mktemp -d "$TMPDIR/inspection.XXXXXXXX")"
export PYTHONPATH="$SLOP_TREE${PYTHONPATH:+:$PYTHONPATH}"
git show d83f2b3:kern/store/store.kn > "$STORE_TMP/earlier.kn"
args=(--opt --io --files --include "$SLOP_TREE")
bin/guard "$SLOP" build "$STORE_TMP/earlier.kn" "${args[@]}" -o "$STORE_TMP/earlier"
bin/guard "$SLOP" build kern/store/store.kn "${args[@]}" -o "$STORE_TMP/current"
bin/guard timeout 180s python3 -B kern/store/inspect_test.py "$STORE_TMP/current" --limit
bin/guard python3 -B kern/store/measure_inspection.py "$STORE_TMP/earlier" "$STORE_TMP/current"
```

#### Compacting changed attachments

The compactor reads the same verified image, applies every log change
and prepares the new metadata, presence bitmap and dictionary tokens
in memory. It assigns literal numbers in final row order. Removing
the first reference to a file can turn a later reference into a new
literal. Two distinct positions in the validated input already name
distinct values. For bytes in the log, matching lengths and hash
buckets lead to an exact comparison with the earlier file or log value.

Before replacing any table, P3 checks the resulting file size against
the 4,294,967,295 byte reader limit and reserves space to read back
either image on restart. The replacement file gets a new checksum.
The compactor writes in 64 KiB pages and rechecks each pinned literal
as it copies it. Small images and columns with only nulls still use
the normal in-memory input reader. Every table and the final log use
the same [durable replacement procedure](#compaction-and-restart).

After an interrupted write, keep the original tables and log together
and rerun `compact`. A leftover temporary file never serves as the
input. If the source changed in place or became unreadable, restore a
verified copy before retrying. The lock is required throughout.

The [recovery checks](recovery.py) compare the installed bytes with
Slop's reference encoder after 17 interruptions. They also test a
source changed during the write, invalid input, mixed log and file
references, all-null and empty output and duplicate replay.
The [delivery check](../send/attachment_test.py) compares the large
output with a fresh Rust import after replacing one of eleven 16 MiB
files with three bytes.

To compare compaction with the preceding reader revision, run
the build steps above using `git archive 6a97d1a` for the earlier tree.
The driver times a single changed image, including file and directory
syncs. It verifies every result against the Rust import outside the
timer.

```sh
for run in 1 2; do
  bin/guard "${driver[@]}" --compact > "$work/compact-$run.kn"
done
```

#### Measuring watched delivery

Build the earlier checkout from a local archive and run both watchers
against disposable copies of each history.

```sh
source kern/env.sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
work=$(mktemp -d "$TMPDIR/watched.XXXXXXXX")
mkdir "$work/earlier"
git archive c1a7dd0 | tar -xf - -C "$work/earlier"
bin/guard cargo build --locked --offline --example store_import
bin/guard "$work/earlier/kern/watch/build.sh" "$work/base"
bin/guard python3 -B "$work/earlier/kern/send/build.py" "$work/base/durable"
bin/guard kern/watch/build.sh "$work/current"
bin/guard python3 -B kern/send/build.py "$work/current/durable"
export STORE_TMP="$work/current"
for run in 1 2; do
  bin/guard python3 -B kern/send/measure_watcher.py "$STORE_TMP" "$SLOP_TREE" \
    "${CARGO_TARGET_DIR:-target}/debug/examples/store_import" "$work/base" > "$work/times-$run.kn"
done
```

To compare edited histories, use `a3cab1c` for the earlier archive
and add `--mixed` after `"$work/base"` in the measurement command.
This repeats the early prompt revision, updates a prior reply,
replays a ticket and removes a temporary message before each set
of samples. The copies are identical for each pair.

To include usage, first-request counts, issues, tools and attachments,
use `f4638e9` for the earlier archive and `--receipts` in place of
`--mixed`. This Linux test uses 32, 8,192 and 65,536 prior turns. Each
timed send has a fresh parent process. Its `peak_kib` field is the
largest resident set of any single child reported by `RUSAGE_CHILDREN`.
It excludes fixture generation and verification. Child peaks cannot
be added to infer the memory of the whole process group.

The [driver](../send/measure_watcher.py) takes four warmup pairs and
32 measured pairs for each history. Side 0 uses the earlier store.
The watcher, durable controller, provider adapter and receipt binaries
must match. Elapsed times include process startup, real sync calls and
the offline Python child. CPU sums child user and system time. Release
uses a simulated clock to advance past the hold. The controller exits
before acceptance. Resolve and settle run even after a successful
reply so the measurement includes recovery. Input copies, integrity
checks and teardown are outside the reported total.

#### Measuring the store

To measure the cost of checking headers, run from the private repository
root with the compiler environment configured. Use the same compiler
for both builds. The [measurement](measure_format.py) times fresh
processes, alternates execution order and verifies every reply and
saved file on independent copies of the same synthetic workspace.
The logged layout case adds 16,000 changes in 160 complete transactions
on a table outside the pane query. The save includes durable publication. Verification happens outside
the timed interval. Add `--messages` after the two binaries to measure
a search of 32,768 messages from one image and from a half-replayed
history. Both must return only the thread containing the final marker.

```sh
source kern/env.sh
work=$(mktemp -d /var/tmp/p3-format.XXXXXXXX)
git show c6e4cd4:kern/store/store.kn > "$work/earlier.kn"
bin/guard "$SLOP" build "$work/earlier.kn" --io --files --include "$SLOP_TREE" -o "$work/earlier"
bin/guard "$SLOP" build kern/store/store.kn --io --files --include "$SLOP_TREE" -o "$work/current"
bin/guard python3 -B kern/store/measure_format.py "$work" "$work/earlier" "$work/current"
```

For the relationship checks, substitute `66f82ef` for the earlier
revision and add `--opt` to both builds. Run the same benchmark with
`--links` after the binaries. It adds a shorter search through the
replayed history, thread creation and message editing. Each pair must
leave identical files. The current reader reopens both sets of edited
data with `check-links` outside the timer.

For write latency, build `19f38e4` and the current revision with
`--opt`. Pass `--writes` to the same benchmark. It measures a prompt
edit, a child thread with a handoff and a root thread without one.
The original 1,188 messages retain their references. The two longer
workloads extend the first thread to bring the workspace to 32,768
messages, stored either entirely in the table or half in 128 log
frames. Each pair must produce the same output and saved bytes, keep
the original log prefix and pass a fresh relationship check.

Use `--writes --shuffle` to test whether the alternating order affects
a result. This keeps four warmup pairs, then shuffles who starts within
each eight-pair block using seed 1. Both builds go first four times per
block. The `order` table records which build went first in each measured
pair. Every workload uses the same order.

To compare the ordered name check with its predecessor, use the same
compiler and scratch directory. The [column benchmark](measure_columns.py)
also builds a control that uses the single-token fallback for every
string. It runs all six orders of the three programs, then repeats them
six times for 36 measured groups. It checks the reply and filesystem
metadata after each read.

```sh
git show e78ab63:kern/store/store.kn > "$work/widths.kn"
bin/guard "$SLOP" build "$work/widths.kn" --io --files --include "$SLOP_TREE" -o "$work/widths"
bin/guard python3 -B kern/store/measure_columns.py "$work" "$work/widths" "$work/current"
```

### Workspace snapshots

To try the [offline desktop](../desktop/README.md#offline-window) on a
disposable database, use a private destination that does not yet exist.
The importer copies every table. Keep the original database.

```sh
umask 077
bin/guard cargo run --locked --example store_import -- /path/to/state.db /path/to/imported-store
bin/guard kern/desktop/check
kern/desktop/window.py --store /path/to/imported-store
```

#### Import and recovery

Use an existing private parent directory on a local filesystem that
supports renaming a directory without replacing a destination. Keep the
source and its SQLite side files together. The importer reads one
transaction, checks the version and declarations, then writes to a
private sibling whose name starts with `.p3-import-`. The destination
appears after file and directory syncs and one rename. Another program
can create the target first. The importer then refuses to replace it.

* Exit 78 means the workspace needs a compatible reader. Keep the
  original intact. For a known older format, upgrade a private backup
  with the Rust app before conversion. Do not edit `user_version` or
  drop an unfamiliar table to make the check pass.
* If the destination is absent after a crash, retry from the original
  database. A hidden staging directory may remain. Keep it private and
  separate from the new attempt. It may contain an incomplete history.
* If the destination exists, including after a parent sync error, keep
  it intact. Compare it with the source snapshot and check it with
  [the native reader](../projects/README.md#native-commands) before use.
  Choose a different unused path for another import. Concurrent commits
  made after the snapshot belong to the next import.
* Read-only SQLite access can create or update a shared-memory index
  and open an empty write-ahead log. Do not delete these files or copy a
  live database without its committed log.

The importer copies data, including binary fields and row IDs. The
SQLite schema, constraints and triggers stay with the source. Hidden or
generated columns, mixed storage classes within one column, more than
4,096 tables and tables above the native cell limit stop the export.
The importer cannot certify that every query will fit in the native
reader's memory budget. `bin/guard kern/store/refresh --check` regenerates
the synthetic images, exercises [import interruptions](import_test.py)
and compares all reference files.

#### SQLite declarations

[The build](../../build.rs) creates a temporary in-memory database from
the application's SQL with bundled SQLite. It records the stored SQL for
87 tables, 25 explicit indexes and nine triggers. The [reader](../../src/store/declarations.rs)
compares these definitions exactly, including defaults, constraints and
the types of empty columns. Reformatting a declaration by hand can
cause refusal even when it means the same thing. SQLite's own internal
objects are excluded.

A clean WAL database can open while a writer is active. Rust checks
again under the writer lock before upgrading, creating a first project,
expiring draft undo or recovering abandoned turns. Rust may add missing
objects and replace specific older name formats and prompt triggers.
The importer requires a complete current schema in the same snapshot
as the rows. Generic databases with no matching workspace object names
among their tables still use the ordinary table conversion rules.

Run `bin/guard kern/store/refresh --check-history` with the private Git
history available. It builds disposable stores from every change to
`src/schema.sql` or `src/catalog.sql` through `d562263`. Each upgraded
store must keep the original project and prompt, export 87 images and
pass the native Slop format check.
The ordinary check includes the incompatible declarations, concurrent
writer and interrupted import cases without requiring Git history.

#### Values and references

The one-time importer checks SQLite integrity, foreign keys, required
fields, primary keys and storage classes before publishing a workspace.
A declared integer cost must be an integer when present. Missing cost
and measured zero remain distinct. Objects outside the trusted schema
cannot supply definitions for these checks.

The bundled SQLite version skips CHECK expressions when reading a
read-only schema. The importer uses the compiled table definition in
SQLite's temporary memory database to enforce these expressions. Each
insert reads the original snapshot, checks one row and discards it.
The source stays read-only. The temporary table has no application
triggers. References are checked in the source, where the other tables
exist. A bad row stops conversion with exit 1. Keep the source intact
and investigate a private backup.

Ordinary Rust reads open SQLite read-only. Writers validate the workspace
after taking the writer lock. A turn watcher reuses its connection for
each short transaction. The alerts and upstream CLI services exit with
78 when a poll detects an incompatible workspace, including after startup.
That status prevents the installed units from relaunching them. An
in-flight external operation can still finish before the next check.

`store DIR workspace [ID ...]` reads the saved pane order or one to four
thread IDs under a single shared lock. It replays the log and returns only
the selected conversations and project names. It leaves out root paths,
account settings, attachments and unrelated threads. The reader can create
`DIR/lock`. It leaves the tables and log unchanged. The query refuses more
than 4,096 messages in a pane or output beyond its 1 MiB buffer. The
desktop applies its own lower limits before displaying a snapshot.

### How the earlier options were dropped

The initial plan compared a native SQLite adapter with implementing
the SQLite file format in Slop. The decision to use Slop tables for
local data came before either prototype. The importer still has to
handle 87 tables, 25 indexes, 9 triggers (two call a function
defined in Rust), 82 foreign keys and 50 CHECK constraints, and the store
runs in WAL mode. A Slop writer of the SQLite format would have had to
reproduce all of that. The import reads SQLite once, through the same
rusqlite code the Rust build uses.

## Ported pieces

| Piece | Rust source | Check | Cases |
| --- | --- | --- | --- |
| Saved and explicit desktop workspace | `Store::layout`, `Store::snapshot` and `Store::messages` | `workspace`, `workspace-grid` | 2 |
| Thread list (snapshot threads: newest 4096 plus panes, model, folder, effort, fast tier, newest pull link) | `Store::snapshot` in `src/store.rs` | `check` case `threads` | 1 |
| One thread's full history (newest 4096 messages and 32 MiB, edited, redo, version, organization flags) | `Store::messages` / `transcript` | `messages-*` (busy, empty, error rows, missing thread) | 5 |
| Thread search (project, title, provider and non-error message bodies, ASCII case folding, newest 4096 threads, 500 results, 512-byte limit) | `Store::find_threads` | `find-*` including the refused 513-byte query | 17 |
| One-time import of every table | none (new) | the 25 cases above run on the imported tables | |
| Change-log replay: native KTL1 reader (12-byte checksummed headers, torn tail ignored, damage before committed data refused) and a keyed merge of each table's last change per key, typed from the final rows | none (Slop's data layer) | `replay.py`: 300 random logs over P3 tables and text, bytes and composite keys against `forms/log.py`, torn tails, four damaged bytes, bad magic, mismatched changes, all 24 successful answers unchanged under empty and torn logs, and `threads`, `find` and `messages` seeing a logged title and body | 300+ |
| Queries hold a shared lock on `DIR/lock` until exit | none (Slop's data layer) | `replay.py`: readers wait for an exclusive lock with file modes 0600 and 0400, reject an invalid lock path, and read an immutable snapshot without a lock file | 4 |
| Change-log writer: `store DIR append` takes `DIR/lock` alone, reads the log, cuts a torn tail with `resize` and `sync`, writes the magic into an empty log, appends one framed record in one `write` and syncs | none (Slop's data layer) | `replay.py`: 40 appends with torn tails between them read back exactly and replay like the reference, three bad payloads and a damaged log refused with the log unchanged, eight concurrent writers give eight records and no torn tail | 4 |

If a reader lacks write access, it opens the existing lock file read-only
and takes a shared lock. If permissions or a read-only filesystem prevent
creation and the lock file is absent, the reader assumes the snapshot is
immutable. Other errors stop the query. Writers always require the lock.

### Layout and desktop workspace

`store DIR layout` returns an `id` column with one thread per row in
saved position order. An empty layout returns just the header.
`store DIR save-layout [ID ...]` replaces the saved panes, in order,
and returns no output. Omit all IDs to clear the layout. The exclusive
lock covers reading the current panes and thread index, checking the
requested IDs and appending one KTL1 transaction with the deletes and
puts. Clearing an already empty layout needs no record.

As in `Store::save_layout`, the four-pane limit comes first. Missing
threads and duplicates fail in argument order. A thread removed before
the writer acquires its lock is missing. There is no layout version in
Rust. Two valid saves serialize and the last one wins. An invalid call
leaves the previous order and log untouched.

`store DIR workspace` still returns the selected projects, threads,
panes and messages under one shared lock. Without IDs it uses the saved
layout and refuses an empty selection. Explicit IDs override the saved
layout for that query only. The original `workspace` and `workspace-grid`
cases compare both forms with Rust.

`store DIR desktop-view` adds message versions, a focus hint and up to
six other threads from the selected projects for the writable desktop.
It always reads the saved order. Use the [branch build](../branch/README.md#desktop-pane-transactions)
to change that order and create the associated thread in one transaction.

`store DIR workspace-id` reads the 16-byte `sync-id` shared by Rust
thread links and sync. It returns all 32 lowercase hexadecimal digits.
If the file is absent, the first request creates it under the exclusive
lock using random bytes, a synced private staging file, rename and
directory sync. A malformed file stops recovery. Imports and ordinary
desktop snapshots do not invoke this command. Keep `sync-id` with its
store when moving it and use a separate local recovery directory.

[The Rust fixture](../../examples/store_reference/panes.rs) freezes 19
calls to `save_layout` with the error and `layout` result after each.
[layouts.py](layouts.py) checks the sequence with continuous replay and
again with compaction between saves, including reorder, replace, repeated
clear, signed limits, duplicates, missing and excessive IDs. It exercises
every prefix of a four-pane write, malformed arguments, concurrent readers,
a stale writer, gaps in imported positions, malformed changes and eight
forced stops during replacement of the panes table and log. Compaction
requires valid positions, distinct final threads and a matching thread
for each pane. It reads the replayed thread index under the same lock.

### Preview binding

`store DIR preview-current THREAD PANE` reads a 32-byte lowercase hex
turn ID on standard input before acquiring the shared lock. It checks
the saved one-based pane and the matching live turn against one committed
log prefix. Both stop flags must be zero. The only output is `1` and an
LF for a current binding or `0` and an LF for a mismatch. A failed read
is an error. The command never changes a turn or returns the live table.

### Local report writes

The standalone store and the composed branch store accept the same calls.
They take metadata in arguments and do not consume stdin. Use a synthetic
copy of the imported store to exercise them.

| Command after `store DIR` | Effect |
| --- | --- |
| `capture-crash PID EXE SIGNAL` | Record a crash notification. Give the executable name or path as one argument |
| `suggest-incident DESTINATION COMPONENT` | Record a local suspected bug for `omarchy` or `boocode`. The latter also accepts `p3code`, `tasto`, `pbraincode` and `omarchycode` |
| `dismiss-incident ID COUNT` | Close only the reviewed occurrence count of an open or unconfirmed report |

Each success returns one Slop table row under `id occurrences`. For
example, an initial capture can return `6 1`. Pass those two integers to
`dismiss-incident` only after review. On status 2 with
`The report changed. Reload it.`, reread the inbox. Do not retry with
an unreviewed count. Closed, submitting, published and missing rows give
this same refusal. Dismissal preserves all other fields, including local
thread and delivery references. It never retracts a publication.

For crash capture use a positive PID through 2147483647. Supply a signal
number from 1 through 64, a literal `SIG` followed by 1 to 12 uppercase
ASCII letters or digits, or `-` for unknown. Numeric spelling is preserved.
The CLI bounds numeric signals at 512 bytes including any leading zeroes
and a plus sign. PID text fits 1024 bytes. Executable and component
arguments fit 131072 bytes subject to the host argument limit.
The path is never opened. Classification checks the exact final filename
against Rust's `boocode`, `boocode-desktop`, `boocode-remote` and earlier
executable names before checking the original Omarchy path prefixes.
Only the first 64 Unicode scalars of the basename or suggested component
are considered. Letters, numbers, periods, underscores and hyphens survive,
other characters separate words, and an empty result becomes `Application`.
Pass metadata only. There is no collection of journal text, process
arguments, core data or credentials, no automatic watcher and no publishing.

Capture computes the same lowercase BLAKE3 fingerprint as Rust, including
the legacy `pBrainCode` source key. New and refreshed rows use Rust's
`BooCode` source label. An existing report with the same fingerprint
keeps its ID even when its old source reads `P3 Code` or `Tasto`.
Only the in-memory hash input uses Rust's tuple spelling. PID is outside the fingerprint. An open match
keeps its ID and first timestamp, refreshes source, PID and last timestamp,
and increments the count up to 2147483647. Once saturated, that count
cannot distinguish a newer occurrence, as in Rust. A closed or pending
match leaves the original untouched and gets a new row. The clock uses
the same local filesystem seconds as receipts. Replay, lookup and the
single full-row KTL1 commit run under the exclusive store lock. Readers
keep the original 13 columns and the existing leading integer key.

[The offline cases](reference/incidents.txt) come from the
[Rust example](../../examples/store_reference_incidents.rs) using
`Store::capture_crash`, `Store::suggest` and `Store::dismiss_incident`.
Run `bin/guard kern/store/refresh --check-incidents` to compare fresh
Rust rows and the packed Rust alphanumeric ranges. The table has four
ranges per row to stay within Slop's 256-row limit across both include
roots. The [native checks](incidents.py) run in `bin/guard kern/store/check`.
They compare 30 successes and 17 failures, including a pre-rename row,
a saturated count and unconfirmed delivery. Fresh wall times are checked
against the call interval. Seeded and retained times must match exactly.
Additional checks cover concurrent captures, stale and competing dismissals,
readers, 356 incomplete update and dismissal frames, damaged data and eight
interrupted table and log replacements. The store has no new automatic
fault hook for failed turns.

### Creating a thread

`store DIR thread PROJECT PROVIDER [PARENT]` returns a one-row `id`
table. This implements `Store::thread` for an existing project. It uses
the [native profiles](../accounts/README.md) or the Rust built-ins when
no definitions are saved. Names are case sensitive. The command checks
the imported `disabled` table and rejects unknown or disabled names. It
does not read account files or launch a provider. The model override
in `thread_with_model` remains open.

Creation holds the exclusive lock across replay, validation, allocation
of the next integer ID and the synced transaction. New threads start idle
with the title `New thread`. A parent must belong to the same project.
Children inherit the parent folder when present. The handoff cutoff is
the latest parent message ID including errors, or zero for an empty
history. The snapshot records versions from the newest 32 non-error
messages, skipping unversioned rows only after applying that limit.
The thread, folder, handoff and revision rows commit together.

[The Rust fixture](../../examples/store_reference/creation.rs) exercises
eight creations and seven refusals on a separate synthetic store. Its
first checkpoint disables a built-in name and versions a long history.
The freezer compares all 87 tables after every accepted call. The
[creation check](creation.py) replays the frozen changes and compares
returned IDs, errors, tables, the sidebar and a saved four-pane workspace.
It repeats with compaction between calls, retries nine interrupted writes
and races four children of the same parent. Coverage includes an empty
history, a final error row and a grandchild with an inherited folder.

### Saved text turns

Use one process per command. Each successful call holds `DIR/lock`
exclusively from replay through a single synced KTL1 frame. The process
then writes one Slop table row with its header. It never starts a provider.
Send the exact UTF-8 body on stdin and close the pipe. There is no added
newline. Validation failures exit 2 with a diagnostic, empty stdout and
the old log intact. If the caller loses the response after a commit,
inspect the store before retrying.

| Command after `store DIR` | Stdin | Result columns |
| --- | --- | --- |
| `begin THREAD [PROVIDER]` | Prompt of 1 to 131072 bytes | `thread turn prompt provider root lean request` |
| `finish THREAD TURN assistant MS` | Confirmed text up to 2 MiB | `thread turn reply status` |
| `finish THREAD TURN stopped MS` | Empty | `thread turn reply status` |
| `finish THREAD TURN failed MS` | Error text up to 2 MiB | `thread turn reply status` |
| `recover THREAD TURN` | Empty | `thread turn reply status` with null reply |

`turn` is 32 lowercase hexadecimal digits from 16 random bytes. `prompt`
and `reply` are integer message IDs. Keep the thread and turn together for
every callback. `MS` is nonnegative elapsed work time in milliseconds,
clamped to 4294967295. Text must be nonblank and free of NUL. The first
word of a prompt cannot be `/brain` or `/github`.

Begin updates the title for the first user prompt, marks the thread
running, moves the prompt to the end of the catalog and saves the message,
selection, live turn and unanswered work row together. The request uses
up to 32 previous non-error messages and 96 KiB of formatted history.
Long bodies keep up to 8192 opening and 24576 closing scalars, with the
same omission marker and UTF-8 byte budget as Rust. Pending provider
handoffs record the actual history count and bytes with zero files.
Inserting messages leaves edit, redo and context versions alone.

Both [provider pickers](../accounts/README.md#handoff-preview) use the
same history scan in count-only mode. It measures the cut points and
formatted byte length without copying message bodies into a request.
Bodies up to 32,768 bytes always fit the per-message scalar limit, so
the scan skips counting their individual characters. Larger bodies use
the UTF-8 boundaries above. [Turn tests](turns.py) check the byte and
scalar cutoffs, including exact fits and a cut inside a four-byte scalar.

For a [watched request](../provider/README.md#boundary), supply the
expected provider (`Claude`, `Codex`, `OpenCode` or an existing `Grok` preset)
to begin. This also refuses a
provider mismatch or a complete request over 131072 bytes before commit.
Use the returned `request` as the prompt, `root` as the only directory,
`lean` as flag 1 when set, and zero files, model, effort and home.
Without a provider argument the storage command accepts the built-in
profile set, and the full request may exceed the watched input limit.
The caller owns the executable, deadline, cancellation and result stream.

Finish requires the same live turn, an unanswered work row and the
original unedited prompt at the end of that thread with its selection.
It saves the reply and elapsed time with zero tools. An assistant reply
sets `idle` and saves one usage row with the default harness, current
Unix seconds and unknown counts. A stop saves error text `Stopped` and
status `stopped`. Failure saves the supplied error and status `failed`.
All outcomes remove just that live turn and its permission, progress
and GitHub creation rows. A stale callback cannot finish a replacement.

The watcher should hold an exclusive advisory flock on
`DIR/thread-THREAD.lock` before begin and through finish. Keep the file
in place across runs. On restart, read `store DIR table live_turns 1`
and call recover for each abandoned thread and exact turn. Recovery
tries the thread lock without waiting and refuses a held lock or stale ID.
An unwatched turn has no protection from explicit recovery. Recovery
cleans up like a stop but leaves the prompt and unanswered work row
without adding a message or resending anything. There is no automatic
sweep or cleanup of a running thread missing its live ID.

Standalone `begin` takes a saved thread with default settings
and one registered canonical directory. Imported projects must have one
root without JSON escapes. For [native projects](../projects/README.md)
the composed [watcher](../watch/README.md) supports 1 to 32 ordered roots.
Both paths check every directory component without following symlinks
and verify the saved device and inode. They refuse missing identities,
thread folder or model settings, effort, fast service,
enabled project CI, thread watches and project file recovery. Custom
profiles, queued delivery, attachments, quotes,
session updates, automatic Action learning and the separate post-failure incident
transaction remain outside this text-only interface.

A delegated thread requires a handoff from its immediate parent in the
same project. Parent messages beyond the cutoff or with a changed version
are excluded. A missing version represents zero. The combined context is
bounded to 32 non-error messages and 96 KiB. Finishing or recovering the
turn preserves the parent link.

[The Rust example](../../examples/store_reference/turns.rs) uses only
a disposable echo and a failing executable. It captures six committed
starts inside `run_notified`, six finishes, six invalid calls, a busy
call during every turn and reopening an interrupted start. The
[freezer](freeze_turns.py) compares all 87 imported tables. It substitutes
the temporary project path and identity, random IDs, elapsed time and
usage timestamp, and checks the independent failure incident separately.
[The native tests](turns.py) compare the exact echoed requests and
changed tables across restarts, including a handoff with edited history,
reused prompts, compaction between calls and a recovered turn. They
exercise four concurrent starts, competing finishes and recovery, held
locks, stale callbacks, cleanup scoped to one turn, six torn starts, five
torn finishes, corrupt final frames, the 32-message limit, lean mode and
the prompt, request and reply bounds. Only synthetic stores are used.

### Finishing a watched turn

Use `store DIR finish-receipt THREAD TURN MS LEAN` for a saved text
turn. It accepts one [binary receipt, version 1](../provider/README.md#store-contract-version-1)
on stdin, followed by EOF. Success returns the same one-row table as
`finish`, with columns `thread turn reply status`. A provider failure
can be a successful store commit. Inspect the returned status.

1. Keep the watcher lock described above. Capture the thread, turn,
   provider and lean bit returned by `begin` together with the private
   event stream. Use `Grok` explicitly for an existing enabled desktop
   preset. Its lean bit must be 0. Starts reject custom definitions and
   changes to a preset command, arguments or home. The [OpenCode preset](../watch/README.md#opencode-adapter)
   requires one folder and default mode. Harness 4 has no first context
   and requires one cumulative model report on success. Stops and errors
   may arrive before any report.
2. After the runner exits, reduce just its own stream with the harness,
   launch mode and runner exit code. Wait for reducer exit 0 before
   submitting its bytes. Startup errors without terminal events need
   the plain `finish` command or explicit recovery.
3. Pass elapsed milliseconds and the captured `LEAN` (0 or 1). The wire
   carries no thread or turn ID. Only the caller can associate a stream
   with those IDs. The store checks the mode against that argument,
   never against later settings. Under the lock it verifies the current
   thread, live ID, unanswered work record, prompt and saved provider.
   Stale, duplicate and malformed callbacks exit 2 without changing the
   log. A rejected packet leaves the turn available for a valid finish
   or recovery. Inspect the store if the caller loses the response.

The reader requires complete bounded records, valid UTF-8 without NUL,
canonical labels, consecutive retained tool numbers, consistent issue
totals, unique normalized models and no trailing bytes. The
[check](receipts.py) compares the store layout declarations byte for
byte with [receipt_wire.kn](../provider/receipt_wire.kn). The standalone
store and composed branch build use different include roots.

The reply, status, work, receipt rows and live-turn cleanup share one
synced transaction. Outcome 0 saves the confirmed assistant body and
marks the thread idle. Codex accepts a nonempty whitespace answer.
Outcome 1 saves the single-line failure reason (up to 4096 bytes) and
124 saves `Agent timed out`. Both mark the thread failed. Outcome 130
saves `Stopped` and marks it stopped. These three outcomes use error
messages. Preview and review text never enter the receipt.

- `reply_context` stores the first measured token count capped at
  100000000 and the launch bit, including a measured zero. Absent
  context creates no row. There is no separate mode row for a reply
  without context.
- `reply_usage` takes up to eight normalized model rows from the last
  report. The reducer keeps the first occurrence per model. Unknown
  counts and cost are null, zero stays zero, and output includes
  reasoning. Excessive or inconsistent token counts become unknown in
  the reducer independently of cost. The store rejects noncanonical
  wire values. An empty report or an assistant reply with no report
  gets one unknown row. Errors without a report get none.
- `reply_turns` holds the total calls (up to 4096) and elapsed time.
  `turn_issues` records positive problem counts, including unfinished
  work. `activity` and `tool_details` retain the newest 1024 calls in
  start order with the original one-based number and source
  `local:TURN:ZERO_BASED_INDEX`. One local clock sample supplies UTC
  activity timestamps and Unix usage seconds. A [version 2 receipt](../provider/README.md#timed-activity)
  supplies per-tool milliseconds. Version 1 leaves them null. The Rust
  schema stores no separate failure count.

The offline check reduces synthetic events and compares 16
[original Rust finishes](../provider/reference/receipt) and 13
[OpenCode finishes](../provider/reference/opencode/turns).
It recreates the paired, cancellation and late-refusal streams
without any provider processes. The [standalone Rust fixture](../../examples/store_reference_receipts.rs)
uses `Store::record_reply` for three replies. Regenerate and compare
those KTB1 files with `bin/guard kern/store/refresh --check-receipts`.
Only generated message IDs and usage timestamps need aligning in that
comparison. The general refresh also runs the earlier synthetic turn
fixtures.

Tests cover 200 incomplete prefixes, 57 invalid packets, wrong IDs,
a changed launch setting, duplicate callbacks, conflicting stored rows,
four concurrent finishes, recovery racing finish, six torn log cuts,
a corrupt complete frame and interrupted table replacement. The maximum
4212792-byte version 1 receipt combines a 2 MiB answer, 1024 pairs of 256-scalar
labels and eight 200-byte model names. The timed test also checks all
1024 durations in a 4220984-byte version 2 receipt. The test checks all 87 table
images after compaction. No desktop, live runner or real profile is
needed for the receipt checks.

### Saved tool activity

The writable `desktop-view` includes an optional `saved_work` table before
`firsts`. Each row contains `message record elapsed tools issues turn`.
Rows are sorted by message ID. The store joins issues by turn and projects
saved replies in open threads with calls or at least 2,000 ms of work.
An unfinished turn, ambiguous reply or invalid turn key gets no header.
Opening checks the activity and tool detail column names. The summary
does not decode the tool events. For consecutive IDs the reader checks the predicted
row against the real message ID. Gaps fall back to a binary search. Only the three validated
roles and hexadecimal turn keys bypass general JSON string escaping.

Use `store DIR reply-tools THREAD MESSAGE VERSION RECORD` to expand one
reply. The reader checks the message owner, role, version and saved turn
under a shared lock. It matches the thread, exact local turn prefix and
tool event kind, takes the latest 64 events by ID and returns them oldest
first. Labels follow the Rust 256-scalar limit and control filtering.
Only saved display fields travel to the desktop. The caller must match
the echoed identity, counts, elapsed time and 32 turn bytes before display.

The little-endian header `<4q4I32s` holds the four arguments, elapsed
milliseconds, total calls, issues, returned calls and hexadecimal turn.
Each `<IIqII` row holds ordinal, state, elapsed milliseconds, title length
and detail length, then both UTF-8 strings. State 2 means completed, 3
failed, 4 declined and 5 interrupted. A missing detail row has ordinal 0.
A duration of -1 means unknown. The complete response fits in 132,688 bytes.
Existing workspace text and table limits still apply to the summary.

With `kern/env.sh` sourced, pass the store executable to
`bin/guard python3 -B kern/store/activity_test.py PATH --rust` to compare
against `examples/store_reference_activity.rs` in disposable stores.
`kern/store/check` runs the local controls and reads all 29 reference
finishes before and after compaction. This covers saved activity only.

### First requests and launch settings

Use these commands with empty stdin. The writable `desktop-view` adds an
optional `firsts` table after the existing tables, using the same columns
as `first-requests`. It covers measured replies in the open panes in
ascending message ID order, including error replies. The store joins the
records, versions and effective choices under the same lock as the pane
snapshot, including during a staged pane change. Unmeasured histories
omit this table. Plain `workspace` snapshots and the turn commands keep
their original formats.

| Command after `store DIR` | Result |
| --- | --- |
| `harness` | `command lean` for `claude` then `codex`, including defaults |
| `harness-lean COMMAND` | One `supported lean` row, both zero for unsupported commands |
| `harness-page` | Return the complete desktop settings table under a read lock |
| `set-harness KEY EXPECTED MODE [THREAD MESSAGE VERSION]` | Apply the numeric action from the desktop renderer |
| `harness COMMAND MODE [EXPECTED]` | Save a choice from Settings or Providers and return both choices |
| `first-requests THREAD` | Measured replies, keyed by message, in ascending order |
| `first-request THREAD MESSAGE [VERSION]` | One saved assistant or error reply, even outside the batch |
| `harness COMMAND MODE EXPECTED THREAD MESSAGE VERSION` | Switch from a measured reply and return both choices |

`MODE` and `EXPECTED` are `default` (Harness default, 0) or `lean` (P3 Code
lean, 1). Rust keys the setting by the exact executable name `claude` or
`codex`. Display names, paths, case variants and other aliases are invalid
settings keys. A caller with an already resolved profile can supply its
command. The store reads no profile files. Reply switches use the exact
command of the enabled native profile, or the built-in mapping before
configuration. Disabled names and unsupported commands have no switch.
Starts still require a compatible preset.

Both first-request queries return
`thread message version tokens lean command current`. Read `tokens` and
`lean` together for the caption. They describe the saved first request,
including a reported zero. A reply without a measurement has `~ ~` in
these columns in the point query and no row in the batch. As in
`Store::first_requests`, the batch joins measurements to this thread's
messages before taking the newest 4096, and a missing thread yields only
the header. Edits change the message version and preserve the measurement.
`command current` gives the switch target and its current choice under the
same shared lock, or `~ ~` when unavailable.

For example, if `first-request 61 88 2` returns
`61 88 2 0 1 "claude" 0`, the reply used lean and reported zero tokens.
The next launch uses the default. To switch it back to lean, call
`harness claude lean default 61 88 2`. The exclusive lock covers replay,
checking the current choice, membership, reply version, measurement and
provider, and syncing the one-row KTL1 transaction. Omit the optional
guards for Rust's unconditional settings write. An explicit first
`default` creates a row. Later changes preserve its rowid and repeating
the same choice adds no frame. A stale guard exits 2 with empty stdout
and leaves the log intact. Reload before retrying. The choice guard
compares the effective value, so it cannot detect a change away and back.

`begin` reads the choice while committing the prompt. Keep the returned
lean bit for that turn through receipt reduction and finish. Changing
settings while a turn is running affects subsequent starts only.

[The offline check](harness.py) compares five writes, nine rejected
aliases and measurements across five thread queries with the
[Rust fixture](../../examples/store_reference_harness.rs). It checks
all 87 table images after compaction, a 4096-row page with gaps, stale
and mismatched captions, missing and zero values, invalid rows, a
concurrent reader and four writers, all 42 incomplete prefixes of an
update, a damaged frame and eight interrupted compaction steps. Paired
synthetic receipts exercise each mode of both harnesses. Their counts
are test inputs and give no estimate of live token savings. Rendering
and launching providers remain outside the store.

#### Writable desktop

In a writable workspace, open Settings, Providers or the pane provider
control, or press Ctrl+H. Choose Harness default or P3 Code lean for
Codex or Claude Code. The filled choice is current. On this page Ctrl+1
switches Codex, Ctrl+2 switches Claude Code, Ctrl+R refreshes the choices
and Escape goes back. A successful save returns to the conversation.
The desktop passes the expected choice on every save. The renderer sends
`set-harness` with key 1 for Claude or 2 for Codex, then the displayed
and requested modes (0 for default, 1 for lean). The store checks the
expected mode and any reply target under the same lock as the write.
Update the desktop adapter and store together.

The [native view](../desktop/src/harness.kn) shows the exact first-request
count below each measured reply. It uses the saved launch, even when the
adjacent button offers that same launch for next time. The button submits
the thread, message and version along with the expected choice. Reload
after a conflict. The [transport](../desktop/harness.py) hands the
existing private editors and undo stacks to the refreshed workspace.
A failure to reopen the workspace after a successful save leaves the
choice on disk and the old workspace open.

Run `bin/guard kern/desktop/check` for the [headless tests](../desktop/harness_test.py)
and the original Rust scenes. The desktop retains its existing 1 MiB
scene arena, 65536 form cells and 2048 live messages per pane. Measured
rows share these limits. The check uses synthetic stores, the native
event pipe and in-memory painting. GTK events, real launches and custom
profile resolution are outside this check.

### Explicit project drafts

These commands operate on text the user explicitly saves. They never
capture pane typing, attachments or the sent prompt catalog. They do
not start a provider. Use `store DIR drafts PROJECT` with these arguments.

| Arguments | Result |
| --- | --- |
| `list [BEFORE]` or no arguments | Up to 16 live saves, newest first. Zero starts at the newest. Other cursors exclude their own sequence and all newer ones. |
| `save` | Save the exact UTF-8 text from stdin unless this project already has the same live text. |
| `edit ID` | Read replacement text from stdin. Retire only the specified version. Identical text leaves the version unchanged. |
| `remove ID` or `discard ID` | Retire one version and retain its text locally for undo. |
| `undo ID` | Use the original ID in the undo row. Retire an edit's replacement and restore the old text under a fresh ID. |
| `forget ID` | Drop that undo opportunity without changing the live saves. |

Each successful command returns two Slop tables. `drafts` has columns
`seq id body parallel`. `undo` has `id edit` and at most one row. A
discarded body never appears in the undo table. Errors exit 2 without
a page. Save and edit read at most 131073 bytes and accept up to 131072
bytes of nonblank UTF-8 without NUL. Whitespace is preserved.

The desktop uses `store DIR draft-page PROJECT` with the same operations.
Send the body, one NUL byte and a display title on stdin. Only save and
edit take a nonempty body. The title holds up to 96 Unicode scalars in
384 UTF-8 bytes. The host replaces nonprinting characters with spaces.

The store prepends a `shelf` table with `project older more title`.
A positive list cursor sets `older`. The store sets `more` when it returns
16 rows or omits a row for size. It always returns the first matching
row whole, even if escaping takes it over the 393,216-byte limit. Each
additional row must fit within that limit, counting intervening line
breaks and excluding the final LF. A shortened page still includes
the `undo` table with the ID and edit flag for any unexpired undo.
The two-table `drafts` command retains its original output.

The exclusive lock covers replay, checking the selected version,
expiring old undo rows, validating the proposed changes and returning
the resulting page. All changes share one synced KTL1 record. A no-op
needs no record. Listing can purge expired undo rows, as in Rust's
`manage_drafts`. IDs use 16 bytes from Linux `/dev/urandom` encoded as
32 lowercase hex digits. A short source or a collision fails the write.
An edit or removal moves the original ID to a higher sequence with a null
body. A stale editor cannot change it again. Replacements keep the
original family, so offline siblings in the same project remain visible
and marked parallel even when the other sibling is off the page.

Undo lasts 600 seconds and is replaced by the next edit or removal in
that project. Slop supplies monotonic time but no Unix time operation.
For an absolute deadline across restarts the task samples the modification
time of a newly created empty file in the locked directory, then unlinks
it. This assumes a local filesystem with Unix timestamps accurate to a
second. It skips occupied `.draft-clock.0` through `.draft-clock.63`
names and fails if none are available. A crash can leave an empty file.
Undo text stays in local storage until cleanup and compaction. This is
not secure erasure.

The [terminal adapter](../terminal/shelf_store.kn) and this CLI share
`draft_apply` and the same transactions. The adapter also verifies
the workspace identity, thread and project under the lock. Reuse,
replacement and removal require the displayed sequence, immutable ID
and full original bytes. No body appears in argv. A private pipe
returns the project name, availability of Undo and older pages, and
up to 16 complete rows. A terminal cannot select a nonexistent
project. Rust's general list operation returns an empty page there.

Run `bin/guard kern/store/refresh --check-drafts` to regenerate the
Rust draft calls, pages and transaction log in a temporary directory
and compare them with all three checked-in files. This focused option
leaves the full `--check` comparison in place.

[The Rust example](../../examples/store_reference/drafts.rs) seeds two
offline siblings and exercises 41 calls to `Store::manage_drafts`.
[The freezer](freeze_drafts.py) compares all 87 imported tables, labels
random IDs by their first sequence and checks the ten-minute deadlines.
[drafts.py](drafts.py) verifies 23 pages, 18 errors and 17 transactions
both with continuous replay and with compaction between calls. It also
checks pagination, large output, malformed and colliding IDs, short
random input, expiry, concurrent edits and undo, every truncated prefix
of an edit and 16 process interruptions during compaction.

Peer discovery, project-name hashing and exchange of draft change pages
remain outside this command. It operates on already imported families.
The CLI follows the managed Rust operations, including undo for removal.

### Editing

Send the exact UTF-8 body on stdin to `store DIR edit MESSAGE`. Success
returns zero without output. The writer locks before reading the log or
tables. It validates the body, status and current message under that lock,
removes all matching redo rows and saves the old body with the next revision
id. One KTL1 record also replaces the message, advances its version and
deletes its thread's session. Non-error edits advance the thread context and
only direct children whose handoff includes the message. User edits move
the body to the newest catalog id and update the first user message's title.
See `branches::revise`, `Store::title`, `src/schema.sql` and `src/catalog.sql`.

Run `bin/guard kern/store/refresh --check` to regenerate the Rust evidence
in isolation and `bin/guard kern/store/check` to compare Slop. The Rust
example checkpoints a synthetic database before the edits. The importer
reads both states, compares all 87 tables and freezes the eight differences
under `reference/edited`. The executable check compares those tables through
both the native reader and Python replay, then replays over the final tables.
It compares the Rust snapshot and three transcripts too.

[Write tests](writes.py) cover seven accepted edits and nine refusals
(missing, running, empty, Unicode whitespace, NUL, unchanged and overflow),
two redos, catalog reuse, session retention, inclusive handoffs, an excluded
child and a grandchild. They try every prefix of the first edit record,
retry after a torn append, reject interior corruption and race six identical
edits. A blocked writer must see a competing commit made while it waited.
Prompt and error edits accept up to 131072 bytes, assistant edits up to
2097152. Edits and message imports read at most 2097153 bytes. The tests
leave the input pipe open after that byte to check prompt rejection,
the stale-version error and an unchanged log. They also check both sides
of the role limits and malformed UTF-8.
A failed validation leaves even a torn log untouched. Storage failures after
the append can leave an uncertain commit. The tests simulate truncation.
Physical power loss remains untested. The writer rejects exhausted signed ids and versions.

### Undo, redo and conditional edits

| Command | Rust call |
| --- | --- |
| `store DIR edit MESSAGE VERSION` with the new body on stdin | `Store::revise_if_unchanged(message, version, Some(body))` |
| `store DIR undo MESSAGE [VERSION]` | `Store::undo` or `Store::revise_if_unchanged(message, version, None)` |
| `store DIR redo MESSAGE [VERSION]` | `Store::redo` with the optional version |

Omitting the version skips the version check. A supplied version must
equal the replayed message version, initially zero. The exclusive lock
covers replay, the running-thread and version checks, history changes and
the single synced KTL1 append. Stale calls fail before body validation or
history lookup. Success is silent. A refused revision exits 2 and writes
the error to stderr.

Undo pops the newest revision for that message and saves the current
text for redo. Redo moves text in the opposite direction. A new edit after
undo discards that message's redo stack. Restores use the saved text
directly, including historical whitespace. A same-body restore still moves
history and runs the title and reusable prompt rules. Only a changed body
advances the message version, clears its session and, for non-error rows,
invalidates the affected contexts. Forked messages have independent history.
Their source and branch origin stay intact.

[The Rust example](../../examples/store_reference/revisions.rs) creates a
real fork, runs 36 calls and checks that no rejected write committed.
[The freezer](freeze_revisions.py) compares all 87 imported tables between
checkpoints. The first record in `reference/revisions.ktl` prepares the
fixture from `reference/store`. The remaining 19 records hold just the
changed rows after each successful Rust call. `reference/revisions.txt`
contains the command, hex input and Rust outcome, separated by tabs.

[The revision check](revisions.py) starts a fresh process for each call,
replays the entire log and compares all changed tables after each commit.
It checks interleaved histories, repeated undo and redo, a divergent edit,
parent and child contexts, an error row, a fork, sessions and catalog order.
It compares the final parent and fork transcripts. All 17 refusals must
match Rust's error text and preserve every log byte, including a torn tail.
Four writers race the same version for each of edit, undo and redo. Each
race must yield one commit and three stale-version errors.

### Title and history writes

`store DIR title THREAD MESSAGE` reads text from stdin and changes only the
title of a thread whose first user message has that id. It trims Unicode
whitespace, takes the first line, including CRLF handling, and keeps 72
Unicode scalar values. The test projects the seven accepted Rust edits onto
this operation, compares every thread and checks missing and later messages.

`store DIR message THREAD SOURCE ROLE` reads a body up to 2 MiB from stdin
and returns `id inserted` with a 0 or 1 flag. A matching source, thread and
role returns the original id without replacing even an edited body. A
conflicting identity fails. The insert and catalog update share one lock
and record. User bodies enter the catalog only if reusable and the source
does not start with `fork:`. This is the row operation in `src/history.rs`,
without the surrounding archive, attachment or thread migration.

The Rust example calls `Store::import_t3` on a synthetic legacy projection,
first empty to initialize metadata, then once per case. Five inserts, two
retries and a conflict freeze the returned ids, flags and transcript.
Reimport compares all 87 tables again, retaining only `messages` and
`prompts` under `reference/inserted`. Additional native cases reject a
missing thread, a conflicting thread, an invalid role, NUL and a 2 MiB plus
one byte retry. KTB1 and KTL1 require UTF-8 without NUL, even for legacy
text accepted by SQLite. Source keys use a 131072-byte argument buffer and
are subject to the host argument limit. The outer importer selects only
user and assistant rows. The row operation also accepts the schema's error role.

Negative controls: a changed expected row fails the check, and a flipped
byte in a table file is refused with `ktb: table checksum mismatch`.

### Terminal retry receipts

A terminal resend or regeneration can add an optional local
`retry_receipts` table. The [branch helper](../terminal/fork_store.kn)
installs the empty schema under the exclusive store lock before the
first such commit. An empty table is safe after interruption. Existing
imports and ordinary branches need no migration.

The key is the new thread ID. The other fields are the provider label,
the last copied message ID (zero for an empty prefix) and a random
128-bit receipt in lowercase hexadecimal. For a file retry the field
also carries 64 hex digits after the first 32. The request digest covers a
fixed placeholder during preview. After checking the request and
proposed changes under lock, the helper replaces the placeholder with
fresh randomness, reseals the frame and passes the receipt to the
terminal. The terminal acknowledges only after its private session has
saved the retry. The branch, panes and receipt occupy one frame. A
different attempt with identical text gets a different receipt.

The [archive check](../send/archive.kn) hashes the original prompt ID,
ordered file IDs, canonical types, length-prefixed source tokens, names
and MIME types, sizes and BLAKE3 digests of successive 128 KiB chunks.
The final digest uses BLAKE3 with the prefix `retry-files-v1`. A changed
byte invalidates the review even when the name and size match. The
[link check](../send/archive_link.kn) resolves the original prompt for
both resend and regeneration. A file review is eligible only until
the first new message after the copied history tip.

The shared row contains neither retry text nor its digest. The store
compacts these rows with the other changes. Older compactors that
cannot recognize the new table will refuse a log containing it. Keep
the table with the workspace when backing it up. Receipts have no
automatic pruning policy. The [private session](../recovery/README.md#terminal-retry-recovery)
holds the matching text separately.

### Compaction and restart

Run `store DIR compact` explicitly. It takes the same exclusive lock as
edits, checks the current log and syncs it and the directory. Before
publishing anything it validates every touched table and every committed
change, including overwritten puts and deletes. The 43 supported tables are the eight
changed by edits plus `conversation_branches`, `handoff_revisions`,
`thread_speed`, `thread_folders`, `handoffs`, `panes`, `project_drafts`,
`draft_families`, `draft_undo` and nine more for
[branch metadata and attachments](../branch/README.md#compaction-and-limits).
Turns add `reply_turns`, `reply_usage`, `bs_permissions`, `child_progress`
and `github_creations`. Receipts and launch settings add `reply_context`,
`turn_issues`, `activity`, `tool_details` and `harness_modes`. Profiles add
`provider_profiles`, `provider_args`, `provider_choices` and `disabled`.
Local reports use `incidents`. The compactor accepts ordered inserts to
`projects` and `folder_identities`. Previously installed rows must match
exactly, including after interrupted compaction.
All use a single leading integer key,
including the imported rowid of `handoff_revisions`.

Compaction checks column order, types, nullability and keys. It applies
the SQLite value rules to every original row and every committed Put
in a changed table, even when a later edit would hide an invalid value.
The checks cover pane positions, thread status, message roles, positive
message and context versions, live stop flags, branch actions and ancestry,
transfer limits, model and effort lengths, launch settings, first context
and reported usage. Text limits count Unicode scalars. Usage fields keep
missing values distinct from zero.

On `store: invalid stored value`, keep the tables and log together.
No replacement has started. Work from a copy and inspect the original
records before attempting recovery. Compaction checks only the affected
tables. It does not enforce every foreign key or uniqueness constraint.
The raw `append` command retains its existing format checks.

[Recovery tests](recovery.py) use the application schema to judge
individual values. Compare two optimized store binaries on identical
files with `python3 -B kern/store/measure_values.py OLD_STORE NEW_STORE`
after sourcing `kern/env.sh`.

The task prepares each KTB1 image or its
[attachment write plan](#compacting-changed-attachments) in memory.
For each changed table it
creates a new file with mode 0600, writes the image, syncs and closes it,
renames it over the table and syncs the directory. Only after the last
directory sync does it install a four-byte `KTL1` log the same way.
A missing log stays absent. A clean four-byte log is synced in place.
The first append also syncs the directory in case a previous compactor
stopped just after the log rename. A restart can replay the old log
over any mix of old and new tables. Run compact
again to finish. It skips existing `.compact.0` through `.compact.63`
names without modifying them and fails if all are occupied. Replacements
require regular files with a single link and a stable directory shared
only by cooperating processes.

A short magic prefix or incomplete append can be retired. Compaction
refuses damage before committed data, an invalid full frame header or
a complete final frame that fails validation. Normal reads still use
KTL1 torn-tail rules. The 160 MiB arena must fit the log, changed input
files and encoded outputs except for streamed attachment literals.
The task reserves room for replay after any partial installation,
including growth in the decoded cell pool. It fails
before replacing files if these limits would be exceeded.

[compact.py](compact.py) starts on the imported store and compacts the
setup and each successful revision in a fresh process. It compares the
bytes of all 87 tables after each of the 36 calls, including refusals,
then checks both final transcripts. During `refresh --check` the freezer
also verifies that replaying each frozen delta and encoding its results
reproduces the Rust importer's exact table bytes. Repeated compaction,
absent and partial magic and five interrupted append lengths are covered.

[recovery.py](recovery.py) adds a pipe handshake to a disposable build.
It kills the process after the write, file sync, rename and directory sync
for each of 11 tables and the log, 48 stops in all. Each restart reads
the expected rows through the ordinary binary and retries compaction.
A separate restart runs conditional undo immediately after log rename.
A reader and writer must wait across a partial install. A queued compactor
must include a commit made while it waited.

The refusal cases compare every table and log byte before and after.
They cover damage in committed and final frames, unknown magic, unsupported
tables, hidden invalid changes, damaged or missing tables, unsafe links
and all 64 staging names occupied. The retry skips stale files, a directory
and a symbolic link. These are process interruption tests on a local
filesystem. They do not simulate power loss, disk failure or uncooperative
changes to the directory.

### Reproducing the checks

The Rust baseline is `31fa097` with its locked dependencies. Run on x86-64
Linux with a checkout of Slop containing 364b3e3, 133c6d7 and 0283ee4. Source
`kern/env.sh` to locate it. The compiler uses Linux openat2 for includes.
The standalone task uses its directory, native tables and log, plus
`/dev/urandom` for new draft, workspace and turn IDs. Turn start also
checks the registered project directory.

```sh
export TMPDIR=/var/tmp CARGO_BUILD_JOBS=2 RUST_TEST_THREADS=2 CARGO_NET_OFFLINE=true
bin/guard cargo test --locked --test drafts
bin/guard cargo test --locked --test workspace reopening_reclaims_an_abandoned_turn_without_replaying_its_prompt -- --exact
bin/guard cargo test --locked --test workspace layouts_are_atomic_and_local -- --exact
bin/guard cargo test --locked --test workspace edit_undo_and_catalog_survive_restart -- --exact
bin/guard cargo test --locked --test workspace t3_import_preserves_local_edits_and_skips_incomplete_rows -- --exact
bin/guard cargo test --locked --test workspace -- a_stale_editor_cannot_undo_or_overwrite_another_clients_change redo_is_persistent_ordered_and_rejects_a_stale_or_diverged_editor
bin/guard cargo test --locked --lib -- statistics::tests:: work::tests:: harness::tests::
bin/guard cargo clippy --locked --example store_reference --example store_reference_receipts --example store_import -- -D warnings
bin/guard kern/store/refresh --check-receipts
bin/guard cargo clippy --locked --example store_reference_harness -- -D warnings
bin/guard kern/store/refresh --check-harness
bin/guard python3 -B tests/boundaries.py
bin/guard kern/store/refresh --check
bin/guard kern/store/check
bin/guard kern/branch/check
```

## Earlier read-only measurements

Synthetic store: 60 threads, 1,188 messages, 87 tables.

| | Size |
| --- | ---: |
| SQLite `state.db` after a WAL checkpoint | 892,928 bytes |
| KTB1 tables, 87 files | 81,052 bytes |
| Native store executable | 41,432 bytes |

Slop store, x86-64 Linux, 20 runs each including process start:
`threads` 0.44 ms median, `messages 13` 1.06 ms, `find needle` 1.07 ms.
With a 62,951-byte log of 1,000 message edits, `messages 13` takes
2.06 ms and `find needle` 2.24 ms (15 runs, against 1.36 and 1.11 ms
without a log on the same machine at the same time).

The task's storage stays under Slop's 512 MiB cap: 160 MiB of file bytes,
6,291,456 loaded cells, 2,097,152 dictionary entries per column, 2,097,152
messages or threads per answer, 262,144 logged changes and 2,097,152
logged cells.

The KTB1 encoder in `store_import` matches Slop's Python reference
encoder byte for byte on all 87 tables, including the bytes column that
uses tag 6.

<a id="kern-gaps"></a>

## Slop gaps

| Gap | Status |
| --- | --- |
| KTB1 has no bytes or binary64 columns; P3 stores attachments as BLOB and one REAL column | Closed by Slop c79db1f: tag 6 (bytes, same dictionary scheme as text) and tag 7 (binary64 bits) in `forms/storage.md` and the Python codec. The importer writes both and store.kn reads both |
| No native KTB1 encoder for compaction | Closed by Slop 0283ee4. `forms/native/encode.kn` emits checksummed tables after replay and `tests/forms_native.py` checks exact bytes against Python |
| No native KTB1 reader: KTB1 was read only by the Python forms reader | Closed by Slop 133c6d7. `forms/native` supplies the KTB1 reader, KTL1 replay, transaction encoder and framing. `tests/forms_native.py` compares native rows and records with Python |
| No source inclusion: a Slop task cannot share procedures with another file | Closed by Slop 364b3e3. Explicit `--include DIR` expands nested files before verification and session key capture. `tests/include.py` covers lookup, cycles, proof failures and cache invalidation |
| No way to change a stored table without rewriting it | Closed by Slop 8e87ed5: KTL1 change logs (`forms/log.md`, reference `forms/log.py`, `tests/forms_log.py`) with keyed puts and deletes, checksummed headers so mid-file damage is refused, and idempotent replay so compaction can stop anywhere. store.kn replays it natively |
| No file creation, fsync, rename, truncate or locking in tasks | Closed by Slop 9fa6fd4: `create`, `seek`, `sync`, `lock`, `resize`, `rename`, `unlink` and `mkdir` under a new `--files` authority, x86-64 only (AArch64 fails closed with E09), differential tests against Python's os module |
| One text representation shared with the language | Agreed with core's `docs/text.md` (Slop 31b2dc6): UTF-8 bytes in a `buf` arena, a value is a start and a byte length, null is length -1. store.kn uses it |
| Task procedure calls used as statements must return 0, and `entries`, `utf8`, `bytes`, `in`, `fold` are reserved words | Learned while porting; not defects |

## Next

Extend compaction to more schemas, then add schema changes, history search
and broader recovery. Compare each with Rust on the same inputs, including corrupt
and locked stores.
